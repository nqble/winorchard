//! A plain-text log for finding out what went wrong: what WinOrchard ran, how long it took, how it ended.
//! It lives in `<data folder>\logs\app.log` and never holds anything more personal than app names and ids, what was
//! searched for, and the folders in an error message. What failed also goes into "Report a problem"
//! (`problem_report.rs`), which hides names.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::app_info;

/// A log that grows past this becomes the previous log, and the one before it is dropped: never more than two.
const MAX_LOG_BYTES: u64 = 1024 * 1024;
/// Marks a line about something that went wrong, so `recent_problems` finds it.
const PROBLEM: &str = "FAILED";
/// Long enough for any useful error; PowerShell's can go on for pages.
const MAX_LINE_CHARS: usize = 500;
const SECONDS_PER_DAY: u64 = 86_400;

pub fn log_file() -> PathBuf {
    app_info::data_dir().join("logs").join("app.log")
}

fn previous_log(file: &Path) -> PathBuf {
    file.with_file_name("app.previous.log")
}

pub fn log(line: &str) {
    // Tests would write into the log of the WinOrchard installed on the same PC.
    if !cfg!(test) {
        write(&log_file(), line);
    }
    if cfg!(debug_assertions) {
        eprintln!("{line}");
    }
}

/// Logs something that went wrong.
pub fn problem(line: &str) {
    log(&format!("{PROBLEM}: {line}"));
}

fn write(path: &Path, line: &str) {
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    if fs::metadata(path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
        let _ = fs::rename(path, previous_log(path));
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = writeln!(file, "{}  {}", timestamp(SystemTime::now()), one_line(line));
}

/// Runs `work`, then logs how long it took and how it ended.
pub fn timed<T, E: std::fmt::Display>(
    what: &str,
    work: impl FnOnce() -> Result<T, E>,
    describe: impl FnOnce(&T) -> String,
) -> Result<T, E> {
    let started = Instant::now();
    let result = work();
    let seconds = started.elapsed().as_secs_f64();
    match &result {
        Ok(value) => log(&format!("{what}: {} in {seconds:.1} s", describe(value))),
        Err(error) => problem(&format!("{what} after {seconds:.1} s: {error}")),
    }
    result
}

/// The newest logged problems, oldest first.
pub fn recent_problems(count: usize) -> Vec<String> {
    let file = log_file();
    let read = |path: &Path| fs::read_to_string(path).unwrap_or_default();
    newest_problems(&(read(&previous_log(&file)) + &read(&file)), count)
}

fn newest_problems(log: &str, count: usize) -> Vec<String> {
    let problems: Vec<&str> = log.lines().filter(|line| line.contains(PROBLEM)).collect();
    let first = problems.len().saturating_sub(count);
    problems[first..].iter().map(|line| line.to_string()).collect()
}

/// If WinOrchard crashes, says where in the log. Released builds stop at once on a crash (`panic = "abort"` in
/// Cargo.toml), so without this a crash leaves no trace. The crash's message stays out: it could hold any data.
pub fn log_crashes() {
    note_crashes_in(log_file());
}

fn note_crashes_in(file: PathBuf) {
    let started = Instant::now();
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |crash| {
        let place = crash.location().map_or("an unknown place".to_string(), |place| {
            format!("{}:{}", place.file().replace('\\', "/"), place.line())
        });
        let minutes = started.elapsed().as_secs() / 60;
        let line = format!(
            "{PROBLEM}: {} crashed in {place}, {minutes} min after it started",
            app_info::VERSION
        );
        write(&file, &line);
        usual(crash);
    }));
}

/// Without line breaks and terminal colors, so every entry stays one line, and not endless.
fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain = without_colors(&words.join(" "));
    if plain.chars().count() <= MAX_LINE_CHARS {
        return plain;
    }
    let start: String = plain.chars().take(MAX_LINE_CHARS).collect();
    format!("{start}…")
}

/// PowerShell colors its errors with codes like `ESC[31;1m`: drops everything from ESC to the closing letter.
fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut in_code = false;
    for character in text.chars() {
        if character == '\u{1b}' {
            in_code = true;
        } else if !in_code {
            plain.push(character);
        } else if character.is_ascii_alphabetic() {
            in_code = false;
        }
    }
    plain
}

/// Date and time (UTC), like "2026-12-22 00:36:55.626Z".
pub fn timestamp(time: SystemTime) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let (year, month, day) = date(since_epoch.as_secs() / SECONDS_PER_DAY);
    let seconds = since_epoch.as_secs() % SECONDS_PER_DAY;
    format!(
        "{year}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}Z",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        since_epoch.subsec_millis()
    )
}

/// Year, month and day of a number of days after 1 January 1970.
fn date(mut days: u64) -> (u64, usize, u64) {
    let is_leap = |year: u64| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let mut year = 1970;
    while days >= 365 + u64::from(is_leap(year)) {
        days -= 365 + u64::from(is_leap(year));
        year += 1;
    }
    let february = 28 + u64::from(is_leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    (year, month, days + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right_around_leap_days_and_new_year() {
        let at = |seconds| timestamp(UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(at(0), "1970-01-01 00:00:00.000Z");
        assert_eq!(at(1_709_164_800), "2024-02-29 00:00:00.000Z");
        assert_eq!(at(1_709_251_200), "2024-03-01 00:00:00.000Z");
        assert_eq!(at(1_798_761_599), "2026-12-31 23:59:59.000Z");
        assert_eq!(at(1_798_761_600), "2027-01-01 00:00:00.000Z");
    }

    #[test]
    fn an_entry_is_one_plain_line_of_limited_length() {
        assert_eq!(
            one_line("\u{1b}[31;1mNot found\u{1b}[0m\r\n  at line 1"),
            "Not found at line 1"
        );
        assert_eq!(one_line(&"é".repeat(600)).chars().count(), MAX_LINE_CHARS + 1);
    }

    #[test]
    fn only_the_newest_problems_are_picked() {
        let log = "1  FAILED: a\n2  winget updates: 3 found\n3  FAILED: b\n4  FAILED: c\n";
        assert_eq!(newest_problems(log, 2), ["3  FAILED: b", "4  FAILED: c"]);
        assert!(newest_problems("", 2).is_empty());
    }

    #[test]
    fn a_full_log_is_kept_as_the_previous_one() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("app.log");
        fs::write(&file, "x".repeat(MAX_LOG_BYTES as usize + 1)).unwrap();
        write(&file, "new");
        assert!(fs::read_to_string(&file).unwrap().ends_with("  new\n"));
        assert!(fs::metadata(previous_log(&file)).unwrap().len() > MAX_LOG_BYTES);
    }

    #[test]
    fn a_crash_is_logged_with_its_place_but_not_its_message() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("app.log");
        let before = std::panic::take_hook();
        note_crashes_in(file.clone());
        let crashed = std::thread::spawn(|| panic!("private words")).join();
        std::panic::set_hook(before);
        assert!(crashed.is_err());
        let problems = newest_problems(&fs::read_to_string(&file).unwrap(), 5);
        assert!(problems[0].contains("crashed in src/debug.rs:"), "{problems:?}");
        assert!(!problems[0].contains("private"), "{problems:?}");
    }
}
