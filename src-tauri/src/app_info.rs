//! The app's identity in one place: its name, version and where it keeps its files.
//! Anything that shows the name or writes a file asks here instead of spelling it out.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub const NAME: &str = "WinOrchard";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `%LOCALAPPDATA%\WinOrchard`: settings, caches and logs. Created on first use.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(NAME)
}

/// Written beside the file first and then put in its place: another part of WinOrchard may read it at any moment, and
/// half a list reads as an empty one.
pub fn save_json(file: &Path, value: &impl Serialize) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
    let new = file.with_extension("new");
    fs::write(&new, serde_json::to_vec(value)?)?;
    fs::rename(&new, file)
}
