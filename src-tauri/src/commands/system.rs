//! The System tab: is Topgrade installed, which tools can it update, what would one run, and updating the chosen ones.
//! The work is in `topgrade/`; what waits for Topgrade runs on a worker thread because it takes seconds. Sample mode
//! answers with made-up tools and never starts Topgrade (`sample.rs`).

use std::sync::Arc;

use tauri::{AppHandle, State};

use super::packages::on_worker;
use crate::sample::{self, Sample};
use crate::topgrade::log::LogPart;
use crate::topgrade::runs::{ToolRuns, ToolRunsView};
use crate::topgrade::steps::TopgradeStep;
use crate::topgrade::{self, SystemResult, Topgrade};

#[tauri::command]
#[specta::specta]
pub fn topgrade_available(sample: State<'_, Sample>) -> bool {
    sample.active() || topgrade::locate().is_some()
}

#[tauri::command]
#[specta::specta]
pub async fn topgrade_steps(
    sample: State<'_, Sample>,
    topgrade: State<'_, Arc<Topgrade>>,
) -> Result<Vec<TopgradeStep>, String> {
    if sample.active() {
        return Ok(sample::tools());
    }
    let topgrade = Arc::clone(&topgrade);
    on_worker(move || topgrade.find_steps()).await?
}

/// The commands updating this tool would run.
#[tauri::command]
#[specta::specta]
pub async fn preview_tool(
    sample: State<'_, Sample>,
    topgrade: State<'_, Arc<Topgrade>>,
    id: String,
) -> Result<SystemResult, String> {
    if sample.active() {
        return sample.preview_tool(&id);
    }
    let topgrade = Arc::clone(&topgrade);
    on_worker(move || topgrade.preview(&id)).await?
}

/// Updates these tools one after another; only those the last check offered.
#[tauri::command]
#[specta::specta]
pub fn update_tools(
    app: AppHandle,
    sample: State<'_, Sample>,
    topgrade: State<'_, Arc<Topgrade>>,
    runs: State<'_, Arc<ToolRuns>>,
    ids: Vec<String>,
) -> Result<(), String> {
    let tools = if sample.active() {
        sample.chosen_tools(&ids)?
    } else {
        topgrade.chosen(&ids)?
    };
    runs.start(&app, tools);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn tool_runs(runs: State<'_, Arc<ToolRuns>>) -> ToolRunsView {
    runs.view()
}

/// What a tool of this run, or of the last one, printed so far.
#[tauri::command]
#[specta::specta]
pub fn tool_log(runs: State<'_, Arc<ToolRuns>>, id: String) -> Option<LogPart> {
    runs.log(&id)
}

/// Lets the running tool finish and drops the rest.
#[tauri::command]
#[specta::specta]
pub fn stop_after_tool(app: AppHandle, runs: State<'_, Arc<ToolRuns>>) {
    runs.stop_after_current(&app);
}

/// Ends a running tool at once; the ones after it still run.
#[tauri::command]
#[specta::specta]
pub fn end_tool(runs: State<'_, Arc<ToolRuns>>, id: String) {
    runs.end_tool(&id);
}

/// Forgets a finished run.
#[tauri::command]
#[specta::specta]
pub fn clear_tool_runs(app: AppHandle, runs: State<'_, Arc<ToolRuns>>) {
    runs.clear(&app);
}
