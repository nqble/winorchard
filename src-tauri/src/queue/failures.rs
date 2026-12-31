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
/// The end of what a tool printed says why it failed.
const TOOL_LINES: usize = 40;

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
    /// Of a command-line tool: the last lines it printed.
    pub printed: Vec<String>,
}

pub fn default_file() -> PathBuf {
    app_info::data_dir().join("failures.json")
}

/// Notes how one app or tool ended. `printed`: what a tool printed.
pub fn remember(file: &Path, item: &QueueItem, outcome: &Outcome, printed: &[String]) {
    let mut failures = load(file);
    let known = failures.len();
    failures.retain(|failure| !super::is_app(item, &failure.id, &failure.source));
    if outcome.success && failures.len() == known {
        return;
    }
    if !outcome.success {
        failures.push(Failure {
            time: debug::timestamp(SystemTime::now()),
            action: item.action,
            name: item.pkg.name.clone(),
            id: item.pkg.id.clone(),
            source: item.pkg.source.clone(),
            version: item.pkg.version.clone(),
            available: item.pkg.available.clone(),
            message: outcome.message.clone(),
            printed: printed[printed.len().saturating_sub(TOOL_LINES)..].to_vec(),
        });
    }
    failures.drain(..failures.len().saturating_sub(KEPT));
    save(file, &failures);
}

/// Written beside the file first and then put in its place: an AI app may read it at any moment.
fn save(file: &Path, failures: &[Failure]) {
    let new = file.with_extension("new");
    let written = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))
        .and_then(|_| fs::write(&new, serde_json::to_string(failures).unwrap_or_default()))
        .and_then(|_| fs::rename(&new, file));
    if let Err(error) = written {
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
        remember(&file, &item("A.A"), &ended(false, "Blocked"), &[]);
        remember(&file, &item("B.B"), &ended(false, "No space"), &[]);
        remember(&file, &item("a.a"), &ended(false, "In use"), &[]);
        let messages = |failures: Vec<Failure>| failures.into_iter().map(|failure| failure.message).collect::<Vec<_>>();
        assert_eq!(messages(load(&file)), ["No space", "In use"]);
        remember(&file, &item("A.A"), &ended(true, ""), &[]);
        assert_eq!(messages(load(&file)), ["No space"]);
    }

    #[test]
    fn only_the_newest_failures_and_the_end_of_a_tools_output_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("failures.json");
        let printed: Vec<String> = (0..100).map(|line| line.to_string()).collect();
        for number in 0..KEPT + 5 {
            remember(
                &file,
                &item(&format!("App.{number}")),
                &ended(false, "Blocked"),
                &printed,
            );
        }
        let failures = load(&file);
        assert_eq!((failures.len(), failures[0].id.as_str()), (KEPT, "App.5"));
        assert_eq!(failures[0].printed, printed[100 - TOOL_LINES..]);
    }

    #[test]
    fn a_success_without_an_earlier_failure_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("failures.json");
        remember(&file, &item("A.A"), &ended(true, ""), &[]);
        assert!(!file.exists());
    }
}
