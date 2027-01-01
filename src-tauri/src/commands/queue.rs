//! The queue of updates and installs: add, remove, stop, clear, and find one that was cut off. The work itself is in
//! `queue/`, which tells the window about every change with a `QueueChanged` event.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::queue::pending::{self, PendingApp};
use crate::queue::{Queue, QueueView};
use crate::sample::Sample;
use crate::shortcuts::Shortcuts;
use crate::shown::Shown;
use crate::winget::{Action, Package};

/// The queue as it is now, for a window that just opened.
#[tauri::command]
#[specta::specta]
pub fn queue(queue: State<'_, Arc<Queue>>) -> QueueView {
    queue.view()
}

/// Updates or installs these apps after whatever is already waiting. `elevate`: one administrator prompt for several.
/// `shortcuts`: what the apps may add. An app no list has shown is left out.
#[tauri::command]
#[specta::specta]
pub fn add_to_queue(
    app: AppHandle,
    queue: State<'_, Arc<Queue>>,
    shown: State<'_, Shown>,
    packages: Vec<Package>,
    action: Action,
    elevate: bool,
    shortcuts: Shortcuts,
) {
    queue.add(&app, shown.only(packages), action, elevate, shortcuts);
}

/// Takes out an app that is still waiting; a running one is never cut off.
#[tauri::command]
#[specta::specta]
pub fn remove_from_queue(app: AppHandle, queue: State<'_, Arc<Queue>>, id: String, source: String) {
    queue.remove(&app, &id, &source);
}

/// Takes out everything that is waiting, so the queue ends after the running app.
#[tauri::command]
#[specta::specta]
pub fn stop_queue(app: AppHandle, queue: State<'_, Arc<Queue>>) {
    queue.stop(&app);
}

/// Forgets the results of finished apps.
#[tauri::command]
#[specta::specta]
pub fn clear_finished(app: AppHandle, queue: State<'_, Arc<Queue>>) {
    queue.clear_finished(&app);
}

/// The updates left over because WinOrchard was closed halfway; empty when the last run finished or one is going on.
#[tauri::command]
#[specta::specta]
pub fn interrupted_updates(sample: State<'_, Sample>, queue: State<'_, Arc<Queue>>) -> Vec<PendingApp> {
    if sample.active() || queue.view().running {
        return Vec::new();
    }
    pending::load(&pending::default_file())
}
