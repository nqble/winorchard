//! The queue: every update and install goes through it. Normal apps may run up to `MAX_ACTIVE` at once: WinGet
//! downloads first and takes its cross-process install lock only for the installer itself, so downloads overlap and
//! unsafe installers wait their turn. Runtimes, PowerShell and apps whose shortcuts need watching still run alone. It
//! runs here in Rust, on its own thread, so it carries on whatever the window does. After each change the window gets
//! the whole queue as a `QueueChanged` event; `commands/queue.rs` holds what the window can ask for. Order: `order.rs`.
//! Carrying on after WinOrchard was closed halfway: `pending.rs`. Administrator rights: `admin.rs`. Installing without
//! shortcuts: `shortcuts.rs`.

mod admin;
pub mod order;
pub mod pending;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::sample::{self, Sample};
use crate::shortcuts::{Before, Shortcuts, watches};
use crate::winget::{self, Action, Outcome, Package, cache, errors};
use crate::{debug, elevated, icons, in_use};
use admin::Admin;
use order::Rank;

/// Normal apps that may be running at once. Kept small: each one is a PowerShell and a WinGet process of its own.
const MAX_ACTIVE: usize = 3;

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

/// The whole queue, as the window shows it.
#[derive(Debug, Clone, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    /// Goes up with every change, so the window can tell which of two answers is newer.
    pub revision: u32,
    /// In the order they run: finished ones first, then the running ones, then those waiting.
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

    /// The running apps are never cut off; everything after them leaves the queue.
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

    /// Up to `limit` waiting apps from the front. A runtime, PowerShell, or an app whose shortcuts need watching goes by
    /// itself, so its installer cannot disturb another running one or share a shortcut snapshot.
    fn next_wave(&self, limit: usize) -> Vec<QueueItem> {
        let Some(first) = self.next() else {
            return Vec::new();
        };
        let rank = order::rank(&first.pkg);
        if rank != Rank::Normal || watches(first.action, first.shortcuts) {
            return vec![first.clone()];
        }
        let mut wave = Vec::new();
        for item in self
            .items
            .iter()
            .filter(|item| item.state == ItemState::Waiting && order::rank(&item.pkg) == rank)
        {
            if wave.len() >= limit || watches(item.action, item.shortcuts) {
                break;
            }
            wave.push(item.clone());
        }
        wave
    }

    fn mark_running(&mut self, wave: &[QueueItem]) {
        for wanted in wave {
            if let Some(item) = self
                .items
                .iter_mut()
                .find(|item| item.state == ItemState::Waiting && is_app(item, &wanted.pkg.id, &wanted.pkg.source))
            {
                item.state = ItemState::Running;
            }
        }
        self.items.sort_by_key(|item| match item.state {
            ItemState::Waiting => 2,
            ItemState::Running => 1,
            _ => 0,
        });
    }

    fn finish(&mut self, id: &str, source: &str, outcome: Outcome) {
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.state == ItemState::Running && is_app(item, id, source))
        else {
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

    /// The updates a cut-off queue would have to carry on with. Installs aren't offered again: they aren't in the
    /// list of updates the window offers them from.
    fn unfinished_updates(&self) -> Vec<pending::PendingApp> {
        self.items
            .iter()
            .filter(|item| item.action == Action::Update)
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

    /// Runs what is waiting, wave after wave, including apps added meanwhile.
    fn work(&self, app: &AppHandle) {
        debug::log("Queue started");
        let mut admin = Admin::default();
        let mut shared_shortcuts = Vec::new();
        loop {
            let wave = self.change(app, |view| view.next_wave(MAX_ACTIVE));
            if wave.is_empty() {
                if !shared_shortcuts.is_empty() {
                    self.change(app, |view| view.asking_for_admin = true);
                    elevated::delete_shared_shortcuts(&std::mem::take(&mut shared_shortcuts));
                    self.change(app, |view| view.asking_for_admin = false);
                }
                // Under one lock, so an app added at the last moment either is seen here or starts a new run.
                let more = self.change(app, |view| {
                    let more = view.next().is_some();
                    view.running = more;
                    more
                });
                if more {
                    continue;
                }
                break;
            }
            let pretend = app.state::<Sample>().active() || sample::is_sample_id(&wave[0].pkg.id);
            if !pretend {
                // Peek first: `prepare` blocks on the UAC prompt, and it needs the whole wave to ask only once.
                admin.prepare(self, app, &wave);
            }
            let wave = self.change(app, |view| {
                // An app removed while Windows was asking must not be run anyway.
                let wave: Vec<QueueItem> = wave
                    .into_iter()
                    .filter(|item| {
                        view.items.iter().any(|waiting| {
                            waiting.state == ItemState::Waiting && is_app(waiting, &item.pkg.id, &item.pkg.source)
                        })
                    })
                    .collect();
                view.mark_running(&wave);
                wave
            });
            if wave.is_empty() {
                continue;
            }
            if pretend {
                std::thread::sleep(sample::RUN_TIME);
                for item in &wave {
                    let outcome = app
                        .state::<Sample>()
                        .action(&item.pkg.id, item.action == Action::Update);
                    self.change(app, |view| view.finish(&item.pkg.id, &item.pkg.source, outcome));
                }
            } else {
                let outcomes = run_wave(app, &wave, &mut admin, &mut shared_shortcuts);
                for (item, outcome) in wave.into_iter().zip(outcomes) {
                    record(&item, outcome, self, app);
                }
            }
        }
        debug::log("Queue finished");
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

/// Runs the apps in one wave. Normal apps go in parallel PowerShell processes; the apps the helper covers go to it
/// as one batch. Any slot that falls back to the normal way runs after the others.
fn run_wave(
    app: &AppHandle,
    wave: &[QueueItem],
    admin: &mut Admin,
    shared_shortcuts: &mut Vec<PathBuf>,
) -> Vec<Outcome> {
    let before = if wave.len() == 1 {
        Before::look(app, wave[0].action, wave[0].shortcuts)
    } else {
        None
    };
    let helper_covers: Vec<bool> = wave.iter().map(|item| admin.covers(item)).collect();
    let mut outcomes: Vec<Option<Outcome>> = vec![None; wave.len()];
    std::thread::scope(|scope| {
        let mut normal = Vec::new();
        for (index, item) in wave.iter().enumerate() {
            if helper_covers[index] {
                continue;
            }
            let (action, id, source) = (item.action, item.pkg.id.clone(), item.pkg.source.clone());
            normal.push((index, scope.spawn(move || winget::run_action(action, &id, &source))));
        }
        let helper_outcomes = admin.update_wave(wave);
        for (slot, outcome) in helper_outcomes.into_iter().enumerate() {
            if outcome.is_some() {
                outcomes[slot] = outcome;
            }
        }
        for (index, thread) in normal {
            outcomes[index] = Some(thread.join().unwrap_or_else(|_| stopped()));
        }
    });
    let outcomes: Vec<Outcome> = outcomes
        .into_iter()
        .enumerate()
        .map(|(index, outcome)| {
            outcome
                .unwrap_or_else(|| winget::run_action(wave[index].action, &wave[index].pkg.id, &wave[index].pkg.source))
        })
        .collect();
    if wave.len() == 1
        && let Some(before) = before
        && outcomes[0].success
    {
        shared_shortcuts.extend(before.remove_new());
    }
    outcomes
}

fn stopped() -> Outcome {
    Outcome {
        success: false,
        message: "The update stopped unexpectedly.".into(),
        restart_needed: false,
        code: None,
    }
}

fn record(item: &QueueItem, mut outcome: Outcome, queue: &Queue, app: &AppHandle) {
    if outcome.success {
        remember(item);
        icons::forget(&item.pkg.id);
    } else if errors::may_be_in_use(outcome.code.as_deref()) {
        name_what_uses_it(&item.pkg, &mut outcome);
    }
    queue.change(app, |view| view.finish(&item.pkg.id, &item.pkg.source, outcome));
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
    let (updates, installed) = (cache::default_file(), cache::installed_file());
    match item.action {
        Action::Update => cache::remember_updated(&updates, &installed, &item.pkg),
        Action::Install => cache::remember_installed(&installed, &item.pkg),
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
        let id = view.items[index].pkg.id.clone();
        view.items[index].state = ItemState::Running;
        view.finish(
            &id,
            "winget",
            Outcome {
                success,
                message: if success { "" } else { "Blocked" }.into(),
                restart_needed: false,
                code: None,
            },
        );
    }

    fn ids(view: &QueueView) -> Vec<&str> {
        view.items.iter().map(|item| item.pkg.id.as_str()).collect()
    }

    fn wave_ids(wave: &[QueueItem]) -> Vec<&str> {
        wave.iter().map(|item| item.pkg.id.as_str()).collect()
    }

    fn running(view: &QueueView) -> usize {
        view.items
            .iter()
            .filter(|item| item.state == ItemState::Running)
            .count()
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
    fn a_wave_takes_three_normal_apps_and_leaves_runtimes_and_powershell_alone() {
        let mut view = QueueView::default();
        add(
            &mut view,
            &[
                "A.A",
                "B.B",
                "C.C",
                "D.D",
                "Microsoft.DotNet.Runtime.8",
                "Microsoft.PowerShell",
            ],
        );
        let first = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&first), ["A.A", "B.B", "C.C"]);
        view.mark_running(&first);
        assert_eq!(running(&view), 3);

        let second = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&second), ["D.D"]);
        view.mark_running(&second);

        let runtime = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&runtime), ["Microsoft.DotNet.Runtime.8"]);
        view.mark_running(&runtime);

        let powershell = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&powershell), ["Microsoft.PowerShell"]);
    }

    #[test]
    fn an_app_whose_shortcuts_need_watching_runs_alone() {
        let mut view = QueueView::default();
        let watched = Shortcuts {
            desktop: false,
            start_menu: true,
        };
        view.add(vec![package("A.A")], Action::Install, true, BOTH);
        view.add(vec![package("B.B")], Action::Install, true, watched);
        view.add(vec![package("C.C")], Action::Install, true, BOTH);
        let wave = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&wave), ["A.A"]);
        view.mark_running(&wave);
        let wave = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&wave), ["B.B"]);
        view.mark_running(&wave);
        let wave = view.next_wave(MAX_ACTIVE);
        assert_eq!(wave_ids(&wave), ["C.C"]);
    }

    #[test]
    fn a_wave_marks_every_app_running_and_finishes_the_one_named() {
        let mut view = QueueView::default();
        add(&mut view, &["A.A", "B.B"]);
        let wave = view.next_wave(MAX_ACTIVE);
        view.mark_running(&wave);
        assert_eq!(running(&view), 2);
        view.finish(
            "B.B",
            "winget",
            Outcome {
                success: false,
                message: "Blocked".into(),
                restart_needed: false,
                code: None,
            },
        );
        assert_eq!(view.items[0].state, ItemState::Running);
        assert_eq!(view.items[1].state, ItemState::Failed);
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
        run_next(&mut view, true);
        view.items[1].state = ItemState::Running;
        let left: Vec<String> = view.unfinished_updates().into_iter().map(|app| app.id).collect();
        assert_eq!(left, ["B.B", "C.C"]);
    }
}
