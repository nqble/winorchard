//! When the queue asks for administrator rights. `elevated.rs` starts one helper that may update a fixed list of
//! apps after one Windows prompt. Apps added later aren't on its list: when enough of them wait, a new helper, for
//! everything still to do, takes over after another prompt. A single app asks by itself, if it needs to at all.

use std::collections::HashSet;

use tauri::AppHandle;

use super::order::{self, Rank};
use super::{ItemState, Queue, QueueItem};
use crate::elevated::{self, Helper, Start};
use crate::winget::{Action, Outcome, Package, errors};
use crate::{debug, per_user};

/// The fewest apps that are worth an administrator prompt; a single app asks on its own anyway.
const MIN_APPS_FOR_HELPER: usize = 2;

/// The helper of one run of the queue.
#[derive(Default)]
pub struct Admin {
    helper: Option<Helper>,
    /// Apps Windows already asked about, so a No isn't followed by the same question.
    asked: HashSet<String>,
}

impl Admin {
    /// Called before each app; asks Windows if that is worth it now. Blocks until the user answered.
    pub fn prepare(&mut self, queue: &Queue, app: &AppHandle, next: &QueueItem) {
        // A PowerShell update closes PowerShell processes, the helper's included: let it go first.
        if order::rank(&next.pkg) == Rank::PowerShell {
            self.helper = None;
            return;
        }
        if self.asked.contains(&next.pkg.id) || !wants_helper(next) {
            return;
        }
        let waiting: Vec<Package> = queue
            .view()
            .items
            .into_iter()
            .filter(|item| item.state == ItemState::Waiting && wants_helper(item))
            .map(|item| item.pkg)
            .collect();
        if !worth_asking(&waiting, &self.asked) {
            return;
        }
        self.asked.extend(waiting.iter().map(|pkg| pkg.id.clone()));
        queue.change(app, |view| view.asking_for_admin = true);
        let declined = self.take(Helper::start(&waiting));
        queue.change(app, |view| {
            view.asking_for_admin = false;
            view.admin_declined = declined;
        });
    }

    /// Keeps the helper, if there is one. Returns whether the person said No.
    fn take(&mut self, start: Start) -> bool {
        match start {
            Start::Ready(helper) => self.helper = Some(helper),
            Start::Declined => return true,
            Start::Failed(reason) => debug::problem(&format!("No administrator helper: {reason}")),
        }
        false
    }

    /// Updates the app with the helper; `None` when it has to run the normal way.
    pub fn update(&mut self, item: &QueueItem) -> Option<Outcome> {
        if self.helper.as_ref().is_some_and(Helper::has_ended) {
            debug::problem("The administrator helper stopped early; the rest runs without it");
            self.helper = None;
        }
        let helper = self.helper.as_mut()?;
        let covered = item.action == Action::Update && item.elevate && helper.covers(&item.pkg.id);
        if !covered {
            return None;
        }
        let outcome = helper.update(&item.pkg.id);
        (!errors::refuses_administrator(outcome.code.as_deref())).then_some(outcome)
    }
}

/// Only when at least two of the waiting apps are new to Windows' prompt.
fn worth_asking(waiting: &[Package], asked: &HashSet<String>) -> bool {
    waiting.iter().filter(|pkg| !asked.contains(&pkg.id)).count() >= MIN_APPS_FOR_HELPER
}

/// The helper can't install. Apps installed for this account only (per_user.rs) would land in the wrong place if
/// updated as administrator, and PowerShell would close the helper: those run the normal way.
fn wants_helper(item: &QueueItem) -> bool {
    item.elevate
        && item.action == Action::Update
        && elevated::can_cover(&item.pkg)
        && order::rank(&item.pkg) != Rank::PowerShell
        && !per_user::is_per_user(&item.pkg.name)
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::{Command, Stdio};

    use super::super::tests::{BOTH, package};
    use super::*;

    fn item(id: &str, action: Action, elevate: bool) -> QueueItem {
        QueueItem {
            pkg: package(id),
            action,
            state: ItemState::Waiting,
            message: String::new(),
            elevate,
            shortcuts: BOTH,
        }
    }

    #[test]
    fn one_prompt_for_several_apps_and_none_for_a_single_one() {
        let (a, b, c) = (package("A.A"), package("B.B"), package("C.C"));
        let mut asked = HashSet::new();
        assert!(!worth_asking(std::slice::from_ref(&a), &asked));
        assert!(worth_asking(&[a.clone(), b.clone()], &asked));
        asked.extend(["A.A".to_string(), "B.B".to_string()]);
        assert!(
            !worth_asking(&[b.clone(), c.clone()], &asked),
            "one new app isn't worth it"
        );
        assert!(worth_asking(&[b, c, package("D.D")], &asked));
    }

    /// The queue says "You said No to the Windows prompt" by this.
    #[test]
    fn a_helper_that_didnt_start_is_not_a_no() {
        let mut admin = Admin::default();
        assert!(admin.take(Start::Declined));
        assert!(!admin.take(Start::Failed("The administrator helper didn't start".into())));
    }

    #[test]
    fn apps_after_a_helper_that_died_run_the_normal_way() {
        let mut process = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        process.wait().unwrap();
        let (helper, _other_end) = Helper::for_test(process, "A.A");
        let mut admin = Admin {
            helper: Some(helper),
            ..Admin::default()
        };
        assert!(admin.update(&item("A.A", Action::Update, true)).is_none());
    }

    /// Plays a helper whose update ends with `code`, and returns what the queue is told.
    fn update_ending_with(code: &str) -> Option<Outcome> {
        // Waits for input until this test is done.
        let mut process = Command::new("cmd")
            .args(["/d", "/c", "set /p wait="])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let _keeps_it_open = process.stdin.take();
        let (helper, mut other_end) = Helper::for_test(process, "A.A");
        let mut admin = Admin {
            helper: Some(helper),
            ..Admin::default()
        };
        let answer = format!(r#"{{"Status":"InstallError","Reboot":false,"Message":"","Code":"{code}","Exit":0}}"#);
        writeln!(other_end, "{answer}").unwrap();
        admin.update(&item("A.A", Action::Update, true))
    }

    #[test]
    fn an_app_that_refuses_administrator_rights_runs_the_normal_way() {
        assert!(update_ending_with("0x8A150056").is_none());
        assert!(update_ending_with("0x8A150049").is_some_and(|outcome| !outcome.success));
    }

    #[test]
    fn installs_and_powershell_never_use_the_helper() {
        assert!(wants_helper(&item("Not.Installed.Here", Action::Update, true)));
        assert!(!wants_helper(&item("Not.Installed.Here", Action::Update, false)));
        assert!(!wants_helper(&item("Not.Installed.Here", Action::Install, true)));
        assert!(!wants_helper(&item("Microsoft.PowerShell", Action::Update, true)));
    }
}
