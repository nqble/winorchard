//! What the Installed tab asks before an app is uninstalled, and what stayed afterwards. The uninstalling goes through the
//! queue (`commands/queue.rs`); the work is in `uninstall/` and `leftovers/`.

use std::sync::Arc;

use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use super::packages::on_worker;
use crate::leftovers::{LeftBehind, lists::Leftovers};
use crate::sample::{self, Sample};
use crate::uninstall::{self, UninstallFacts};
use crate::winget::Package;

/// Whether the app can be uninstalled here, and what to know before.
#[tauri::command]
#[specta::specta]
pub async fn uninstall_facts(sample: State<'_, Sample>, pkg: Package) -> Result<UninstallFacts, String> {
    if sample.active() || sample::is_sample_id(&pkg.id) {
        return Ok(sample::uninstall_facts(&pkg.id));
    }
    on_worker(move || uninstall::facts(&pkg)).await
}

/// Whether the app is running, or another program uses its files.
#[tauri::command]
#[specta::specta]
pub async fn is_app_open(sample: State<'_, Sample>, pkg: Package) -> Result<bool, String> {
    if sample.active() || sample::is_sample_id(&pkg.id) {
        return Ok(sample::is_open(&pkg.id));
    }
    on_worker(move || uninstall::is_open(&pkg)).await
}

/// Windows Settings > Apps > Installed apps, for an app that can't be uninstalled here.
#[tauri::command]
#[specta::specta]
pub fn open_windows_apps(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url("ms-settings:appsfeatures", None::<&str>)
        .map_err(|error| error.to_string())
}

/// What uninstalled apps left behind and the person hasn't dealt with yet, checked again.
#[tauri::command]
#[specta::specta]
pub async fn left_behind(
    sample: State<'_, Sample>,
    leftovers: State<'_, Arc<Leftovers>>,
) -> Result<Vec<LeftBehind>, String> {
    let (samples, leftovers) = (sample.active(), Arc::clone(&leftovers));
    on_worker(move || leftovers.current(samples)).await
}

/// Takes a list off the screen; everything on it stays where it is.
#[tauri::command]
#[specta::specta]
pub fn keep_leftovers(leftovers: State<'_, Arc<Leftovers>>, list: u32) {
    leftovers.keep(list);
}

/// Removes the ticked rows; each has its number on the list. `None` when the list is gone meanwhile.
#[tauri::command]
#[specta::specta]
pub async fn remove_leftovers(
    leftovers: State<'_, Arc<Leftovers>>,
    list: u32,
    items: Vec<u32>,
) -> Result<Option<LeftBehind>, String> {
    let leftovers = Arc::clone(&leftovers);
    on_worker(move || leftovers.remove(list, &items)).await
}

/// Puts back everything that was removed from a list.
#[tauri::command]
#[specta::specta]
pub async fn undo_leftovers(leftovers: State<'_, Arc<Leftovers>>, list: u32) -> Result<Option<LeftBehind>, String> {
    let leftovers = Arc::clone(&leftovers);
    on_worker(move || leftovers.undo(list)).await
}

/// Shows a folder or shortcut in File Explorer.
#[tauri::command]
#[specta::specta]
pub fn show_leftover(app: AppHandle, leftovers: State<'_, Arc<Leftovers>>, list: u32, item: u32) -> Result<(), String> {
    let Some(path) = leftovers.path(list, item) else {
        return Ok(());
    };
    app.opener().reveal_item_in_dir(path).map_err(|error| error.to_string())
}
