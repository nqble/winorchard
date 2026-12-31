//! The part of an installer's own log that says why it failed. winget has Windows Installer (.msi) and Inno Setup write
//! one, named `<id>.<version>-<time>.log`, and deletes it after about a week. Other installers leave none.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const LOG_FOLDER: &str = r"Packages\Microsoft.DesktopAppInstaller_8wekyb3d8bbwe\LocalState\DiagOutputDir";
const LINES: usize = 30;
const MAX_LINE_CHARS: usize = 400;
/// The most of a log that is read; the longest seen was 11 MB, of an installer that went well.
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// How Windows Installer marks the step that failed; the reason stands above it.
const FAILED_STEP: &str = "Return value 3";
/// Every setting of the installer and the account's number: no reason in them, but private things.
const LEFT_OUT: [&str; 3] = ["Property(", "PROPERTY CHANGE", "S-1-5-21-"];

/// Of the log an app's installer wrote since `started`; an older one is about another try. Empty when there is none.
pub fn since(started: SystemTime, id: &str) -> Vec<String> {
    let Some(data) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    newest(&Path::new(&data).join(LOG_FOLDER), id, started)
        .and_then(|file| fs::read(file).ok())
        .map(|bytes| telling_lines(&decode(&bytes)))
        .unwrap_or_default()
}

fn newest(folder: &Path, id: &str, started: SystemTime) -> Option<PathBuf> {
    let start = format!("{id}.").to_lowercase();
    let logs = fs::read_dir(folder).ok()?.flatten().filter(|entry| {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        name.starts_with(&start) && name.ends_with(".log")
    });
    logs.filter_map(|entry| {
        let data = entry.metadata().ok()?;
        let written = data.modified().ok()?;
        (written >= started && data.len() <= MAX_BYTES).then(|| (written, entry.path()))
    })
    .max()
    .map(|(_, file)| file)
}

/// Windows Installer writes UTF-16, the others UTF-8.
fn decode(bytes: &[u8]) -> String {
    let Some(wide) = bytes.strip_prefix(&[0xff, 0xfe]) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    let units: Vec<u16> = wide
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Up to the first step that failed, or the log's end.
fn telling_lines(log: &str) -> Vec<String> {
    let lines: Vec<&str> = log
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !LEFT_OUT.iter().any(|part| line.contains(part)))
        .collect();
    let failed = lines.iter().position(|line| line.contains(FAILED_STEP));
    let end = failed.map_or(lines.len(), |line| line + 1);
    lines[end.saturating_sub(LINES)..end]
        .iter()
        .map(|line| line.chars().take(MAX_LINE_CHARS).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_lines_above_the_failed_step_are_the_reason() {
        let after: String = (0..100).map(|number| format!("Cleaning up {number}\r\n")).collect();
        let log = format!(
            "Property(S): USERNAME = Sam\r\n\r\nChoose Everyone.\r\nAction ended: X. Return value 3.\r\n{after}Return value 3."
        );
        assert_eq!(
            telling_lines(&log),
            ["Choose Everyone.", "Action ended: X. Return value 3."]
        );
        assert_eq!(telling_lines(&after).len(), LINES);
        assert_eq!(telling_lines(&after).last().unwrap(), "Cleaning up 99");
        assert!(telling_lines("").is_empty());
    }

    #[test]
    fn both_ways_of_writing_text_are_read() {
        let wide: Vec<u8> = "\u{feff}Größe".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide), "Größe");
        assert_eq!(decode("Größe".as_bytes()), "Größe");
    }

    #[test]
    fn only_a_log_of_this_app_and_this_try_counts() {
        let folder = tempfile::tempdir().unwrap();
        let started = SystemTime::now();
        let write = |name: &str, written: SystemTime| {
            let file = fs::File::create(folder.path().join(name)).unwrap();
            file.set_modified(written).unwrap();
        };
        let minute = Duration::from_secs(60);
        write("App.One.2.0-26-12-30.log", started - minute);
        write("App.Two.2.0-26-12-31.log", started + minute);
        write("App.One.2.0-26.txt", started + minute);
        assert_eq!(newest(folder.path(), "App.One", started), None);
        write("App.One.2.0-26-12-31.log", started + minute);
        let found = newest(folder.path(), "app.one", started).unwrap();
        assert_eq!(found.file_name().unwrap(), "App.One.2.0-26-12-31.log");
    }
}
