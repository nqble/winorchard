//! Settings > AI apps: whether AI apps may read WinOrchard, and the program they start for it. The work is in `mcp/`.

use serde::Serialize;
use specta::Type;

use crate::mcp;

#[derive(Debug, Clone, Serialize, Type)]
pub struct AiAccess {
    pub on: bool,
    /// This program's full path, for the AI app's settings.
    pub program: String,
    pub argument: String,
}

#[tauri::command]
#[specta::specta]
pub fn ai_access() -> Result<AiAccess, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    Ok(AiAccess {
        on: mcp::is_on(),
        program: program.to_string_lossy().into_owned(),
        argument: mcp::ARGUMENT.into(),
    })
}

#[tauri::command]
#[specta::specta]
pub fn set_ai_access(on: bool) -> Result<(), String> {
    mcp::turn(on).map_err(|error| error.to_string())
}
