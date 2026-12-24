//! The Tools tab: is Topgrade installed, which tools can it update, what would one run, its log, and stopping it.
//! Updating them is the queue's (`queue.rs`). The work is in `topgrade/`; what waits for Topgrade runs on a worker
//! thread because it takes seconds. Sample mode answers with made-up tools and never starts Topgrade (`sample.rs`).

use std::sync::Arc;

use tauri::State;

use super::packages::on_worker;
use crate::sample::{self, Sample};
use crate::topgrade::log::LogPart;
use crate::topgrade::logs::ToolLogs;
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

/// What a tool printed in its last update, or so far; `None` when it had none since WinOrchard started.
#[tauri::command]
#[specta::specta]
pub fn tool_log(logs: State<'_, Arc<ToolLogs>>, id: String) -> Option<LogPart> {
    logs.of(&id)
}

/// Ends a running tool at once; the queue carries on with what is after it.
#[tauri::command]
#[specta::specta]
pub fn end_tool(logs: State<'_, Arc<ToolLogs>>, id: String) {
    logs.end(&id);
}
