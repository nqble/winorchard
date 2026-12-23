//! Lists of updates and installed apps, search and details. winget calls take seconds, so each runs on a worker thread
//! and the window stays responsive. The work itself is in `winget/`; sample mode (`sample.rs`) answers instead
//! when it is on, and a sample app is never passed to winget. Updating and installing: `commands/queue.rs`.

use tauri::State;

use crate::sample::{self, Sample};
use crate::winget::details::{self, Details};
use crate::winget::{self, Package};

/// Installed apps with a newer version.
#[tauri::command]
#[specta::specta]
pub async fn list_updates(sample: State<'_, Sample>) -> Result<Vec<Package>, String> {
    if sample.active() {
        return Ok(sample.updates());
    }
    on_worker(winget::list_updates).await?
}

/// The last list of updates, shown at once while `list_updates` checks again.
#[tauri::command]
#[specta::specta]
pub fn cached_updates(sample: State<'_, Sample>) -> Vec<Package> {
    if sample.active() {
        return sample.updates();
    }
    winget::cache::load(&winget::cache::default_file())
}

/// Every installed app as of the last check, for the Installed tab and for Discover to mark what is already installed.
#[tauri::command]
#[specta::specta]
pub fn installed_apps(sample: State<'_, Sample>) -> Vec<Package> {
    if sample.active() {
        return sample.installed();
    }
    winget::cache::load(&winget::cache::installed_file())
}

/// Catalog search, best matches first.
#[tauri::command]
#[specta::specta]
pub async fn search_packages(sample: State<'_, Sample>, query: String) -> Result<Vec<Package>, String> {
    if sample.active() {
        return Ok(sample::search(&query));
    }
    on_worker(move || winget::search(&query)).await?
}

/// Publisher, links and description from the app's catalog entry; `None` when winget has no entry.
#[tauri::command]
#[specta::specta]
pub async fn package_details(sample: State<'_, Sample>, id: String, source: String) -> Result<Option<Details>, String> {
    if sample.active() || sample::is_sample_id(&id) {
        return Ok(None);
    }
    on_worker(move || details::show(&id, &source)).await?
}

/// Runs slow work (a winget or Topgrade call) off the thread that answers the window.
pub async fn on_worker<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}
