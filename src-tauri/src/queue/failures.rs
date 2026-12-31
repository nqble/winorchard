//! The newest failures, kept in `failures.json` in the data folder so an AI app can explain them later (`mcp/`): the
//! queue itself forgets them when WinOrchard closes. An app's failure goes away once the app updates.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::QueueItem;
use crate::winget::{Action, Outcome};
use crate::{app_info, debug};

const KEPT: usize = 20;
/// The end of a log says why it failed.
const LOG_LINES: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    /// In UTC.
    pub time: String,
    pub action: Action,
    pub name: String,
    pub id: String,
    pub source: String,
    /// The version it was, and the one it was going to be.
    pub version: String,
    pub available: Option<String>,
    pub message: String,
    /// The end of the installer's log, or of what a command-line tool printed. Empty when there was none.
    pub log: Vec<String>,
}

pub fn default_file() -> PathBuf {
    app_info::data_dir().join("failures.json")
}

/// Notes how one app or tool ended. `log` is only read after a failure: winget deletes its logs after a week, and a
/// later try leaves another one.
pub fn remember(file: &Path, item: &QueueItem, outcome: &Outcome, log: impl FnOnce() -> Vec<String>) {
    let mut failures = load(file);
    let known = failures.len();
    failures.retain(|failure| !super::is_app(item, &failure.id, &failure.source));
    if outcome.success && failures.len() == known {
        return;
    }
    if !outcome.success {
        let mut log = log();
        log.drain(..log.len().saturating_sub(LOG_LINES));
        failures.push(Failure {
            time: debug::timestamp(SystemTime::now()),
            action: item.action,
            name: item.pkg.name.clone(),
            id: item.pkg.id.clone(),
            source: item.pkg.source.clone(),
            version: item.pkg.version.clone(),
            available: item.pkg.available.clone(),
            message: outcome.message.clone(),
            log,
        });
    }
    failures.drain(..failures.len().saturating_sub(KEPT));
    if let Err(error) = app_info::save_json(file, &failures) {
        debug::problem(&format!("Saving the failures failed: {error}"));
    }
}

/// Oldest first; empty when there are none or the file can't be read.
pub fn load(file: &Path) -> Vec<Failure> {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::ItemState;
    use super::super::tests::{BOTH, package};
    use super::*;

    fn item(id: &str) -> QueueItem {
        QueueItem {
            pkg: package(id),
            action: Action::Update,
            state: ItemState::Running,
            message: String::new(),
            elevate: true,
            shortcuts: BOTH,
        }
    }

    fn ended(success: bool, message: &str) -> Outcome {
        Outcome {
            success,
            message: message.into(),
            restart_needed: false,
            code: None,
        }
    }

    #[test]
    fn an_app_keeps_its_newest_failure_until_it_updates() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("failures.json");
        remember(&file, &item("A.A"), &ended(false, "Blocked"), Vec::new);
        remember(&file, &item("B.B"), &ended(false, "No space"), Vec::new);
        remember(&file, &item("a.a"), &ended(false, "In use"), Vec::new);
        let messages = |failures: Vec<Failure>| failures.into_iter().map(|failure| failure.message).collect::<Vec<_>>();
        assert_eq!(messages(load(&file)), ["No space", "In use"]);
        remember(&file, &item("A.A"), &ended(true, ""), Vec::new);
        assert_eq!(messages(load(&file)), ["No space"]);
    }

    #[test]
    fn only_the_newest_failures_and_the_end_of_a_tools_output_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("failures.json");
        let printed: Vec<String> = (0..100).map(|line| line.to_string()).collect();
        for number in 0..KEPT + 5 {
            remember(&file, &item(&format!("App.{number}")), &ended(false, "Blocked"), || {
                printed.clone()
            });
        }
        let failures = load(&file);
        assert_eq!((failures.len(), failures[0].id.as_str()), (KEPT, "App.5"));
        assert_eq!(failures[0].log, printed[100 - LOG_LINES..]);
    }

    #[test]
    fn a_success_without_an_earlier_failure_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("failures.json");
        remember(&file, &item("A.A"), &ended(true, ""), Vec::new);
        assert!(!file.exists());
    }
}
