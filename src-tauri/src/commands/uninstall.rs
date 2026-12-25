//! What the Installed tab asks before an app is uninstalled. The uninstalling goes through the queue
//! (`commands/queue.rs`); the work is in `uninstall/`.

use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use super::packages::on_worker;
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
