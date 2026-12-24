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
    /// Called before each wave; asks Windows once if the waiting apps are worth it. Blocks until the user answered.
    pub fn prepare(&mut self, queue: &Queue, app: &AppHandle, wave: &[QueueItem]) {
        self.prepare_with(
            queue,
            wave,
            || queue.change(app, |view| view.asking_for_admin = true),
            |granted| {
                queue.change(app, |view| {
                    view.asking_for_admin = false;
                    view.admin_declined = !granted;
                });
            },
            Helper::start,
        );
    }

    /// Looks at the whole wave, not only its first app: an install or a per-user update can lead a wave that also holds
    /// updates the helper can cover. `before`/`after` report the prompt to the window and `start` is injected in tests.
    fn prepare_with(
        &mut self,
        queue: &Queue,
        wave: &[QueueItem],
        before: impl FnOnce(),
        after: impl FnOnce(bool),
        start: impl FnOnce(&[Package]) -> Start,
    ) {
        // A PowerShell update closes PowerShell processes, the helper's included: let it go first.
        if wave.iter().any(|item| order::rank(&item.pkg) == Rank::PowerShell) {
            self.helper = None;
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
        before();
        let granted = match start(&waiting) {
            Start::Ready(helper) => {
                self.helper = Some(helper);
                true
            }
            Start::Declined => false,
            Start::Failed(reason) => {
                debug::log(&format!("No administrator helper: {reason}"));
                false
            }
        };
        after(granted);
    }

    /// Whether the helper takes this app, as `update_wave` will decide it.
    pub fn covers(&self, item: &QueueItem) -> bool {
        self.helper
            .as_ref()
            .is_some_and(|helper| item.action == Action::Update && item.elevate && helper.covers(&item.pkg.id))
    }

    /// Updates the apps the helper covers, all at once through its background jobs. One slot per app; `None`
    /// means it has to run the normal way.
    pub fn update_wave(&mut self, items: &[QueueItem]) -> Vec<Option<Outcome>> {
        if self.helper.as_ref().is_some_and(Helper::has_ended) {
            debug::problem("The administrator helper stopped early; the rest runs without it");
            self.helper = None;
        }
        let Some(helper) = self.helper.as_mut() else {
            return vec![None; items.len()];
        };
        let covered: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.action == Action::Update && item.elevate && helper.covers(&item.pkg.id))
            .map(|(index, _)| index)
            .collect();
        if covered.is_empty() {
            return vec![None; items.len()];
        }
        let ids: Vec<String> = covered.iter().map(|&index| items[index].pkg.id.clone()).collect();
        let outcomes = helper.update_many(&ids);
        let mut results = vec![None; items.len()];
        for (slot, outcome) in covered.into_iter().zip(outcomes) {
            if !errors::refuses_administrator(outcome.code.as_deref()) {
                results[slot] = Some(outcome);
            }
        }
        if self.helper.as_ref().is_some_and(Helper::has_ended) {
            debug::problem("The administrator helper stopped early; the rest runs without it");
            self.helper = None;
        }
        results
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
    use std::sync::Mutex;

    use super::super::tests::{BOTH, package};
    use super::super::{MAX_ACTIVE, QueueView};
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

    /// One prompt for a wave whose first app doesn't take the helper (an install, or an update that doesn't ask for
    /// administrator rights, such as a per-user app). Returns each batch the helper was asked to start with.
    fn prompts_for_wave_with_leading(first: QueueItem) -> Vec<Vec<String>> {
        let queue = Queue {
            view: Mutex::new(QueueView {
                items: vec![
                    first,
                    item("B.B", Action::Update, true),
                    item("C.C", Action::Update, true),
                ],
                ..QueueView::default()
            }),
        };
        let wave = queue.lock().next_wave(MAX_ACTIVE);
        let mut admin = Admin::default();
        let mut prompts = Vec::new();
        for _ in 0..2 {
            admin.prepare_with(
                &queue,
                &wave,
                || {},
                |_| {},
                |packages| {
                    prompts.push(packages.iter().map(|pkg| pkg.id.clone()).collect());
                    Start::Declined
                },
            );
        }
        prompts
    }

    #[test]
    fn one_prompt_for_a_wave_that_starts_with_an_install_or_a_non_helper_update() {
        let expected = vec![vec!["B.B".to_string(), "C.C".to_string()]];
        assert_eq!(
            prompts_for_wave_with_leading(item("A.Install", Action::Install, true)),
            expected,
            "an install leading the wave doesn't stop the two updates asking once"
        );
        assert_eq!(
            prompts_for_wave_with_leading(item("A.PerUser", Action::Update, false)),
            expected,
            "a per-user update leading the wave doesn't stop the two updates asking once"
        );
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
        assert!(admin.update_wave(&[item("A.A", Action::Update, true)])[0].is_none());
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
        let answer =
            format!(r#"{{"Id":"A.A","Status":"InstallError","Reboot":false,"Message":"","Code":"{code}","Exit":0}}"#);
        writeln!(other_end, "{answer}").unwrap();
        admin
            .update_wave(&[item("A.A", Action::Update, true)])
            .into_iter()
            .next()
            .unwrap()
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
