//! Lists of updates and installed apps, search and details. winget calls take seconds, so each runs on a worker thread
//! and the window stays responsive. The work itself is in `winget/`; sample mode (`sample.rs`) answers instead
//! when it is on, and a sample app is never passed to winget. Updating and installing: `commands/queue.rs`, which
//! takes only the apps these lists showed (`shown.rs`).

use tauri::State;

use crate::sample::{self, Sample};
use crate::shown::Shown;
use crate::winget::details::{self, Details};
use crate::winget::last_check::LAST_CHECK;
use crate::winget::{self, Package};

/// Installed apps with a newer version.
#[tauri::command]
#[specta::specta]
pub async fn list_updates(sample: State<'_, Sample>, shown: State<'_, Shown>) -> Result<Vec<Package>, String> {
    let updates = if sample.active() {
        sample.updates()
    } else {
        on_worker(winget::list_updates).await??
    };
    shown.remember(&updates);
    Ok(updates)
}

/// The last list of updates, shown at once while `list_updates` checks again.
#[tauri::command]
#[specta::specta]
pub fn cached_updates(sample: State<'_, Sample>, shown: State<'_, Shown>) -> Vec<Package> {
    let updates = if sample.active() {
        sample.updates()
    } else {
        winget::cache::load(&winget::cache::default_file())
    };
    shown.remember(&updates);
    updates
}

/// Whether the saved list is minutes old, so a window that opens again can do without `list_updates`.
#[tauri::command]
#[specta::specta]
pub fn checked_recently() -> bool {
    LAST_CHECK.is_recent()
}

/// Every installed app as of the last check, for the Installed tab and for Discover to mark what is already installed.
#[tauri::command]
#[specta::specta]
pub fn installed_apps(sample: State<'_, Sample>, shown: State<'_, Shown>) -> Vec<Package> {
    let installed = if sample.active() {
        sample.installed()
    } else {
        winget::cache::load(&winget::cache::installed_file())
    };
    shown.remember(&installed);
    installed
}

/// Catalog search, best matches first.
#[tauri::command]
#[specta::specta]
pub async fn search_packages(
    sample: State<'_, Sample>,
    shown: State<'_, Shown>,
    query: String,
) -> Result<Vec<Package>, String> {
    let found = if sample.active() {
        sample::search(&query)
    } else {
        on_worker(move || winget::search(&query)).await??
    };
    shown.remember(&found);
    Ok(found)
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

#[cfg(test)]
mod tests {
    use tauri::{Manager, async_runtime, test};

    use super::*;

    /// A list that forgets this can't be used: the queue leaves out every app the person picks from it.
    #[test]
    fn every_list_remembers_the_apps_it_showed() {
        type List = fn(State<Sample>, State<Shown>) -> Vec<Package>;
        let lists: [(&str, List); 4] = [
            ("list_updates", |sample, shown| {
                async_runtime::block_on(list_updates(sample, shown)).unwrap()
            }),
            ("cached_updates", cached_updates),
            ("installed_apps", installed_apps),
            ("search_packages", |sample, shown| {
                async_runtime::block_on(search_packages(sample, shown, "sample".into())).unwrap()
            }),
        ];
        for (name, list) in lists {
            // A new app each time, or one list could remember for another.
            let app = test::mock_app();
            app.manage(Sample::default());
            app.manage(Shown::default());
            app.state::<Sample>().configure(true, false);
            let listed = list(app.state(), app.state());
            assert!(!listed.is_empty(), "{name}");
            let taken = app.state::<Shown>().only(listed.clone());
            assert_eq!(taken.len(), listed.len(), "{name}");
        }
    }
}
