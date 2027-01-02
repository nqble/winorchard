//! The queue: every update, install and uninstall goes through it, one app at a time (many Windows installers can't run
//! side by side). It runs here in Rust, on its own thread, so it carries on whatever the window does. After each change
//! the window gets the whole queue as a `QueueChanged` event; `commands/queue.rs` holds what the window can ask for.
//! Order: `order.rs`. Carrying on after WinOrchard was closed halfway: `pending.rs`. Administrator rights: `admin.rs`.
//! Installing without shortcuts: `shortcuts.rs`. Failures kept for later: `failures.rs`.

mod admin;
pub mod failures;
pub mod order;
pub mod pending;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::leftovers::{self, Stayed, lists::Leftovers};
use crate::sample::{self, Sample};
use crate::shortcuts::{Before, Shortcuts};
use crate::topgrade::{self, logs::ToolLogs};
use crate::winget::last_check::LAST_CHECK;
use crate::winget::{self, Action, Outcome, Package, cache, errors, installer_log, installer_reason};
use crate::{debug, elevated, icons, in_use};
use admin::Admin;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ItemState {
    Waiting,
    Running,
    Done,
    /// Done, but Windows has to restart to finish it.
    Restart,
    Failed,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct QueueItem {
    pub pkg: Package,
    pub action: Action,
    pub state: ItemState,
    /// Why it failed, in plain words; empty otherwise.
    pub message: String,
    /// Whether it may use the shared administrator prompt (Settings > "One administrator prompt for several apps").
    #[serde(skip)]
    elevate: bool,
    /// What the app may add; of an update, only `desktop` counts. Sent to the window so trying again keeps the choice.
    pub shortcuts: Shortcuts,
}

impl QueueItem {
    /// A command-line tool, updated through Topgrade, instead of an app.
    fn is_tool(&self) -> bool {
        self.pkg.source == topgrade::SOURCE
    }
}

/// The whole queue, as the window shows it.
#[derive(Debug, Clone, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    /// Goes up with every change, so the window can tell which of two answers is newer.
    pub revision: u32,
    /// In the order they run: finished ones first, then the running one, then those waiting.
    pub items: Vec<QueueItem>,
    pub running: bool,
    /// Windows is asking for administrator rights right now.
    pub asking_for_admin: bool,
    /// The user said No to that prompt during this run, so each app that needs it asks on its own.
    pub admin_declined: bool,
}

/// Sent to the window after every change.
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct QueueChanged(pub QueueView);

impl QueueView {
    /// Adds apps. One already waiting or running is left alone; one that finished before (a failure tried again)
    /// moves to the back. Returns whether the caller has to start the worker.
    fn add(&mut self, packages: Vec<Package>, action: Action, elevate: bool, shortcuts: Shortcuts) -> bool {
        if !self.running {
            self.items.retain(|item| item.state != ItemState::Done);
            self.admin_declined = false;
        }
        for pkg in packages {
            let same = self.items.iter().position(|item| is_app(item, &pkg.id, &pkg.source));
            match same.map(|index| self.items[index].state) {
                Some(ItemState::Waiting | ItemState::Running) => continue,
                Some(_) => drop(self.items.remove(same.unwrap_or_default())),
                None => {}
            }
            self.items.push(QueueItem {
                pkg,
                action,
                state: ItemState::Waiting,
                message: String::new(),
                elevate,
                shortcuts,
            });
        }
        self.sort_waiting();
        let start = !self.running && self.next().is_some();
        self.running |= start;
        start
    }

    /// Runtimes and PowerShell go last, also behind apps added later. Finished and running apps keep their place.
    fn sort_waiting(&mut self) {
        self.items.sort_by_key(|item| {
            let waiting = item.state == ItemState::Waiting;
            (waiting, waiting.then(|| order::rank(&item.pkg)))
        });
    }

    fn remove_waiting(&mut self, id: &str, source: &str) {
        self.items
            .retain(|item| item.state != ItemState::Waiting || !is_app(item, id, source));
    }

    /// The running app is never cut off; everything after it leaves the queue.
    fn stop(&mut self) {
        self.items.retain(|item| item.state != ItemState::Waiting);
    }

    fn clear_finished(&mut self) {
        self.items
            .retain(|item| matches!(item.state, ItemState::Waiting | ItemState::Running));
    }

    fn next(&self) -> Option<&QueueItem> {
        self.items.iter().find(|item| item.state == ItemState::Waiting)
    }

    fn finish(&mut self, outcome: Outcome) {
        let Some(item) = self.items.iter_mut().find(|item| item.state == ItemState::Running) else {
            return;
        };
        item.state = match (outcome.success, outcome.restart_needed) {
            (false, _) => ItemState::Failed,
            (true, true) => ItemState::Restart,
            (true, false) => ItemState::Done,
        };
        item.message = if outcome.success {
            String::new()
        } else {
            outcome.message
        };
    }

    /// The updates a cut-off queue would have to carry on with. Installs and tools aren't offered again: they aren't in
    /// the list of updates the window offers them from. Uninstalling never is: only a person starts that.
    fn unfinished_updates(&self) -> Vec<pending::PendingApp> {
        self.items
            .iter()
            .filter(|item| item.action == Action::Update && !item.is_tool())
            .filter(|item| matches!(item.state, ItemState::Waiting | ItemState::Running))
            .map(|item| pending::PendingApp {
                id: item.pkg.id.clone(),
                name: item.pkg.name.clone(),
            })
            .collect()
    }
}

/// winget's ids don't tell upper from lower case.
fn is_app(item: &QueueItem, id: &str, source: &str) -> bool {
    item.pkg.id.eq_ignore_ascii_case(id) && item.pkg.source == source
}

/// Tauri manages one `Queue` for the whole app (see `main.rs`).
#[derive(Default)]
pub struct Queue {
    view: Mutex<QueueView>,
}

impl Queue {
    pub fn view(&self) -> QueueView {
        self.lock().clone()
    }

    pub fn is_running(&self) -> bool {
        self.lock().running
    }

    pub fn add(
        self: &Arc<Self>,
        app: &AppHandle,
        packages: Vec<Package>,
        action: Action,
        elevate: bool,
        shortcuts: Shortcuts,
    ) {
        let start = self.change(app, |view| view.add(packages, action, elevate, shortcuts));
        if start {
            let (queue, app) = (Arc::clone(self), app.clone());
            std::thread::spawn(move || queue.work(&app));
        }
    }

    pub fn remove(&self, app: &AppHandle, id: &str, source: &str) {
        self.change(app, |view| view.remove_waiting(id, source));
    }

    pub fn stop(&self, app: &AppHandle) {
        self.change(app, QueueView::stop);
    }

    pub fn clear_finished(&self, app: &AppHandle) {
        self.change(app, QueueView::clear_finished);
    }

    /// Runs what is waiting until nothing is, including apps added meanwhile.
    fn work(&self, app: &AppHandle) {
        debug::log("Queue started");
        let mut admin = Admin::default();
        let mut shared_shortcuts = Vec::new();
        while let Some(next) = self.next_or_end(app, &mut shared_shortcuts) {
            let pretend = app.state::<Sample>().active() || sample::is_sample_id(&next.pkg.id);
            if !pretend {
                admin.prepare(self, app, &next);
            }
            // It may have been removed while Windows was asking.
            if !self.begin(app, &next) {
                continue;
            }
            let outcome = if next.is_tool() {
                let logs = app.state::<Arc<ToolLogs>>();
                let outcome = logs.update(app, &next.pkg.id);
                if !pretend {
                    let printed = || logs.of(&next.pkg.id).map(|log| log.lines).unwrap_or_default();
                    failures::remember(&failures::default_file(), &next, &outcome, printed);
                }
                outcome
            } else if pretend {
                std::thread::sleep(sample::RUN_TIME);
                let outcome = app.state::<Sample>().action(&next.pkg.id, next.action);
                if outcome.success {
                    let stayed = leftovers::samples::of(&next.pkg);
                    note_leftovers(app, &next, stayed);
                }
                outcome
            } else {
                let before = Before::look(app, next.action, next.shortcuts);
                let before_uninstall = leftovers::Before::look(&next.pkg, next.action);
                let started = SystemTime::now();
                let outcome = run_one(&next, &mut admin);
                let log = || installer_log::since(started, &next.pkg.id);
                failures::remember(&failures::default_file(), &next, &outcome, log);
                if outcome.success {
                    let stayed = before_uninstall.and_then(|before| before.what_stayed(&next.pkg));
                    note_leftovers(app, &next, stayed);
                }
                if let (true, Some(before)) = (outcome.success, before) {
                    shared_shortcuts.extend(before.remove_new());
                }
                outcome
            };
            self.change(app, |view| view.finish(outcome));
        }
        debug::log("Queue finished");
    }

    /// The next app, or the end of this run. Both under one lock, so an app added at the last moment either is seen
    /// here or starts a new run. Before the end, unwanted shortcuts that need administrator rights go in one prompt.
    fn next_or_end(&self, app: &AppHandle, shared_shortcuts: &mut Vec<PathBuf>) -> Option<QueueItem> {
        if let Some(next) = self.lock().next() {
            return Some(next.clone());
        }
        if !shared_shortcuts.is_empty() {
            self.change(app, |view| view.asking_for_admin = true);
            elevated::delete_shared_shortcuts(&std::mem::take(shared_shortcuts));
            self.change(app, |view| view.asking_for_admin = false);
        }
        self.change(app, |view| {
            let next = view.next().cloned();
            view.running = next.is_some();
            next
        })
    }

    fn begin(&self, app: &AppHandle, next: &QueueItem) -> bool {
        self.change(app, |view| {
            let waiting = view
                .items
                .iter_mut()
                .find(|item| item.state == ItemState::Waiting && is_app(item, &next.pkg.id, &next.pkg.source));
            let Some(item) = waiting else {
                return false;
            };
            item.state = ItemState::Running;
            // An app added while Windows was asking may have been sorted in front of it.
            view.items.sort_by_key(|item| match item.state {
                ItemState::Waiting => 2,
                ItemState::Running => 1,
                _ => 0,
            });
            true
        })
    }

    /// Every change goes through here: it is saved for a restart, and the window hears about it.
    fn change<T>(&self, app: &AppHandle, edit: impl FnOnce(&mut QueueView) -> T) -> T {
        let mut view = self.lock();
        let result = edit(&mut view);
        view.revision += 1;
        if !view.items.iter().any(|item| sample::is_sample_id(&item.pkg.id)) {
            pending::save(&pending::default_file(), &view.unfinished_updates());
        }
        let copy = view.clone();
        // Not held while the window is told: its own calls need the queue too.
        drop(view);
        if let Err(error) = QueueChanged(copy).emit(app) {
            debug::problem(&format!("Couldn't tell the window about the queue: {error}"));
        }
        result
    }

    fn lock(&self) -> MutexGuard<'_, QueueView> {
        // Nothing here can be left half-changed by a panic, so a poisoned lock is still good.
        self.view.lock().unwrap_or_else(|error| error.into_inner())
    }
}

/// After an uninstall, what it left; after an install or update the app is there, so nothing of it is left over.
fn note_leftovers(app: &AppHandle, item: &QueueItem, stayed: Option<Stayed>) {
    let leftovers = app.state::<Arc<Leftovers>>();
    leftovers.forget_app(&item.pkg.id);
    if let (Action::Uninstall, Some(stayed)) = (item.action, stayed) {
        leftovers.add(&item.pkg, stayed);
    }
}

fn run_one(item: &QueueItem, admin: &mut Admin) -> Outcome {
    let started = Instant::now();
    let normal_way = || winget::run_action(item.action, &item.pkg);
    let mut outcome = admin.update(item).unwrap_or_else(normal_way);
    if outcome.success {
        remember(item);
        icons::forget(&item.pkg.id);
    } else if errors::may_be_in_use(outcome.code.as_deref()) {
        explain_failure(&item.pkg, &mut outcome, started.elapsed());
    }
    outcome
}

/// The installer's own reason if it left one: open programs are only the likeliest.
fn explain_failure(pkg: &Package, outcome: &mut Outcome, lasted: Duration) {
    let Some(reason) = installer_reason::find(lasted) else {
        name_what_uses_it(pkg, outcome);
        return;
    };
    outcome.message = errors::quote(&outcome.message, &reason);
    debug::problem(&format!("{}: {}", pkg.id, outcome.message));
}

fn name_what_uses_it(pkg: &Package, outcome: &mut Outcome) {
    let programs = in_use::programs_using(&pkg.name);
    if !programs.is_empty() {
        outcome.message = errors::blame(&outcome.message, &programs);
        debug::problem(&format!("{} is in use by {}", pkg.id, programs.join(", ")));
    }
}

/// Keeps the saved lists right until winget is asked again, which takes a while and can fail.
fn remember(item: &QueueItem) {
    LAST_CHECK.forget();
    let (updates, installed) = (cache::default_file(), cache::installed_file());
    match item.action {
        Action::Update => cache::remember_updated(&updates, &installed, &item.pkg),
        Action::Install => cache::remember_installed(&installed, &item.pkg),
        Action::Uninstall => cache::remember_uninstalled(&updates, &installed, &item.pkg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const BOTH: Shortcuts = Shortcuts {
        desktop: true,
        start_menu: true,
    };

    pub fn package(id: &str) -> Package {
        Package {
            name: id.into(),
            id: id.into(),
            version: "1".into(),
            available: Some("2".into()),
            source: "winget".into(),
        }
    }

    fn add(view: &mut QueueView, ids: &[&str]) -> bool {
        view.add(ids.iter().map(|id| package(id)).collect(), Action::Update, true, BOTH)
    }

    fn run_next(view: &mut QueueView, success: bool) {
        let index = view
            .items
            .iter()
            .position(|item| item.state == ItemState::Waiting)
            .unwrap();
        view.items[index].state = ItemState::Running;
        view.finish(Outcome {
            success,
            message: if success { "" } else { "Blocked" }.into(),
            restart_needed: false,
            code: None,
        });
    }

    fn ids(view: &QueueView) -> Vec<&str> {
        view.items.iter().map(|item| item.pkg.id.as_str()).collect()
    }

    #[test]
    fn apps_added_during_a_run_wait_their_turn_and_start_no_second_worker() {
        let mut view = QueueView::default();
        assert!(add(&mut view, &["A.A"]));
        view.items[0].state = ItemState::Running;
        assert!(!add(&mut view, &["B.B", "a.a"]), "one worker at a time");
        assert_eq!(ids(&view), ["A.A", "B.B"], "the running app isn't added twice");
    }

    #[test]
    fn runtimes_stay_behind_apps_added_later() {
        let mut view = QueueView::default();
        add(
            &mut view,
            &["Microsoft.PowerShell", "Microsoft.DotNet.Runtime.8", "A.A"],
        );
        view.items[0].state = ItemState::Running;
        add(&mut view, &["B.B"]);
        assert_eq!(
            ids(&view),
            ["A.A", "B.B", "Microsoft.DotNet.Runtime.8", "Microsoft.PowerShell"]
        );
    }

    #[test]
    fn stopping_leaves_the_running_app_alone() {
        let mut view = QueueView::default();
        add(&mut view, &["A.A", "B.B", "C.C"]);
        view.items[0].state = ItemState::Running;
        view.remove_waiting("B.B", "winget");
        view.remove_waiting("A.A", "winget");
        assert_eq!(ids(&view), ["A.A", "C.C"]);
        view.stop();
        assert_eq!(ids(&view), ["A.A"]);
    }

    #[test]
    fn a_failure_stays_until_it_is_tried_again_or_cleared() {
        let mut view = QueueView::default();
        add(&mut view, &["A.A", "B.B"]);
        run_next(&mut view, false);
        run_next(&mut view, true);
        view.running = false;
        assert_eq!(view.items[0].message, "Blocked");

        assert!(add(&mut view, &["C.C"]));
        assert_eq!(ids(&view), ["A.A", "C.C"], "only what went well makes room");
        add(&mut view, &["A.A"]);
        assert_eq!(ids(&view), ["C.C", "A.A"]);
        assert_eq!(view.items[1].state, ItemState::Waiting);

        run_next(&mut view, false);
        view.clear_finished();
        assert_eq!(ids(&view), ["A.A"]);
    }

    #[test]
    fn adding_nothing_starts_nothing() {
        let mut view = QueueView::default();
        assert!(!add(&mut view, &[]));
        assert!(!view.running);
    }

    #[test]
    fn only_unfinished_updates_are_kept_for_a_restart() {
        let mut view = QueueView::default();
        add(&mut view, &["A.A", "B.B", "C.C"]);
        view.add(vec![package("D.D")], Action::Install, true, BOTH);
        let tool = Package {
            source: topgrade::SOURCE.into(),
            ..package("scoop")
        };
        view.add(vec![tool], Action::Update, true, BOTH);
        run_next(&mut view, true);
        view.items[1].state = ItemState::Running;
        let left: Vec<String> = view.unfinished_updates().into_iter().map(|app| app.id).collect();
        assert_eq!(left, ["B.B", "C.C"]);
    }
}
