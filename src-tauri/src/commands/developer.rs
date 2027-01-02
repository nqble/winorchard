//! Settings > Developer: sample mode, the log, clearing caches and trying the administrator prompt. The window
//! shows them when "Developer mode" is on. None of them installs or updates anything. Sample mode is in `sample.rs`.

use std::io::ErrorKind;
use std::sync::Arc;

use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::debug::log_file;
use crate::leftovers::lists::Leftovers;
use crate::sample::{self, Sample};
use crate::winget;

/// How many of the log's last lines Settings shows.
const LOG_LINES_SHOWN: usize = 250;

/// Switches sample mode; returns whether it is on (the `--sample` argument keeps it on).
#[tauri::command]
#[specta::specta]
pub fn developer_configure(
    sample: State<'_, Sample>,
    leftovers: State<'_, Arc<Leftovers>>,
    on: bool,
    failures: bool,
) -> bool {
    if !on {
        leftovers.forget_samples();
    }
    sample.configure(on, failures)
}

/// The last lines of the log, oldest first.
#[tauri::command]
#[specta::specta]
pub fn developer_log() -> Result<String, String> {
    let text = match std::fs::read_to_string(log_file()) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error.to_string()),
    };
    let lines: Vec<&str> = text.lines().collect();
    let first_shown = lines.len().saturating_sub(LOG_LINES_SHOWN);
    Ok(lines[first_shown..].join("\n"))
}

#[tauri::command]
#[specta::specta]
pub fn developer_open_log(app: AppHandle) -> Result<(), String> {
    let file = log_file();
    if !file.is_file() {
        return Err("There is no log file yet.".into());
    }
    app.opener()
        .open_path(file.to_string_lossy(), None::<&str>)
        .map_err(|error| error.to_string())
}

/// Deletes the saved lists (updates and installed apps); the next check for updates writes them again.
#[tauri::command]
#[specta::specta]
pub fn developer_clear_cache() -> Result<(), String> {
    winget::last_check::LAST_CHECK.forget();
    for file in [winget::cache::default_file(), winget::cache::installed_file()] {
        match std::fs::remove_file(file) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(())
}

/// Starts the administrator helper for a sample app only, to see the Windows prompt without updating anything.
#[tauri::command]
#[specta::specta]
pub async fn developer_admin_prompt(sample: State<'_, Sample>) -> Result<String, String> {
    use crate::elevated::{Helper, Start};
    if sample.active() {
        return Err("Turn off sample data to test the Windows prompt.".into());
    }
    tauri::async_runtime::spawn_blocking(|| {
        let package = &sample::examples()[0];
        match Helper::start(std::slice::from_ref(package)) {
            Start::Ready(_helper) => Ok("Administrator helper started. No update was requested.".into()),
            Start::Declined => Ok("Windows administrator prompt was declined.".into()),
            Start::Failed(reason) => Err(reason),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}
