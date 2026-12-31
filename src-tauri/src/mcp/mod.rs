//! What an AI app can read of WinOrchard, through a local MCP server (Model Context Protocol). The AI app starts
//! `winorchard.exe --mcp` itself and talks to it over its input and output, one JSON message per line: no network, no
//! window, and it ends with the AI app. Reading only: nothing here updates, removes or changes anything.
//! Messages: `protocol.rs`. What can be asked: `tools.rs`. Decision: docs/decisions/0006-read-only-access-for-ai-apps.md.

mod protocol;
mod tools;

use std::fs;
use std::io::{self, BufRead, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::{app_info, debug};

pub const ARGUMENT: &str = "--mcp";

/// Access is on while this file exists: the window's own settings can't be read from another process.
fn switch_file() -> PathBuf {
    app_info::data_dir().join("ai-access.on")
}

pub fn is_on() -> bool {
    switch_file().exists()
}

pub fn turn(on: bool) -> io::Result<()> {
    turn_in(&switch_file(), on)
}

fn turn_in(file: &Path, on: bool) -> io::Result<()> {
    if on {
        fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
        return fs::write(file, "");
    }
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Answers until the AI app closes the line.
pub fn serve() {
    debug::log_crashes();
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        let Some(answer) = protocol::answer(&line, |name, arguments| tools::call(name, arguments, is_on())) else {
            continue;
        };
        if writeln!(output, "{answer}").and_then(|()| output.flush()).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_can_be_turned_on_and_off_more_than_once() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("new").join("ai-access.on");
        for on in [false, true, true, false, false] {
            turn_in(&file, on).unwrap();
            assert_eq!(file.exists(), on);
        }
    }
}
