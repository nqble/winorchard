//! Sample mode, for trying the screens without touching the PC: made-up apps and System tab tools, and actions that
//! only pretend (optionally failing, to see error states). It is switched on in Settings > Developer (shown by
//! "Developer mode") or with the `--sample` argument; the commands check `Sample::active` before doing real work.
//! Tauri manages one `Sample` for the whole app (see `main.rs`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use crate::topgrade::SystemResult;
use crate::topgrade::steps::{CHECK_FAILED, NEEDS_TERMINAL, READY, TopgradeStep};
use crate::uninstall::{Offer, UninstallFacts};
use crate::winget::{Action, Outcome, Package};

/// Every sample app's id starts like this, so a sample app is never passed to winget even with sample mode off.
const SAMPLE_ID_PREFIX: &str = "WinOrchard.Sample.";

/// How long a pretend tool, update or install "runs": long enough to see the progress and to try "Stop after this step".
pub const RUN_TIME: Duration = Duration::from_millis(1500);

/// The made-up System tab tools: name, id, state and the command a preview shows. One of each state, so every look
/// can be tried. The ids are Topgrade's own shape, but sample mode never starts Topgrade.
const TOOLS: [(&str, Option<&str>, &str, &str); 6] = [
    ("Scoop (sample)", Some("sample_scoop"), READY, "scoop update *"),
    (
        "npm (sample)",
        Some("sample_node"),
        READY,
        "npm update --location=global",
    ),
    ("rustup (sample)", Some("sample_rustup"), READY, "rustup update"),
    (
        "pip3 (sample)",
        Some("sample_pip3"),
        READY,
        "python -m pip install --upgrade pip",
    ),
    ("Containers (sample)", Some("sample_containers"), CHECK_FAILED, ""),
    ("Visual Studio Code extensions (sample)", None, NEEDS_TERMINAL, ""),
];

/// `Sample::mode` values.
const OFF: u8 = 0;
const ON: u8 = 1;
const ON_AND_FAILING: u8 = 2;

#[derive(Default)]
pub struct Sample {
    mode: AtomicU8,
    /// What was last "done" to each sample app this session; the lists then show it as a real one would be.
    changed: Mutex<HashMap<String, Action>>,
}

pub fn is_sample_id(id: &str) -> bool {
    id.starts_with(SAMPLE_ID_PREFIX)
}

impl Sample {
    pub fn active(&self) -> bool {
        self.mode.load(Ordering::Relaxed) != OFF
    }

    /// Switches sample mode; `--sample` on the command line keeps it on. Returns whether it is on now.
    pub fn configure(&self, sample: bool, failures: bool) -> bool {
        let sample = sample || std::env::args_os().any(|arg| arg == "--sample");
        let mode = match (sample, failures) {
            (false, _) => OFF,
            (true, false) => ON,
            (true, true) => ON_AND_FAILING,
        };
        let previous = self.mode.swap(mode, Ordering::Relaxed);
        if previous == OFF || mode == OFF {
            self.changed_apps().clear();
        }
        sample
    }

    pub fn updates(&self) -> Vec<Package> {
        let changed = self.changed_apps();
        let mut apps = examples();
        apps.retain(|package| !changed.contains_key(&package.id));
        apps
    }

    /// What the Installed tab lists: the apps with updates, two without, and one more once it was "installed".
    pub fn installed(&self) -> Vec<Package> {
        let changed = self.changed_apps();
        let mut apps = examples();
        for package in apps.iter_mut().filter(|package| changed.contains_key(&package.id)) {
            package.version = package.available.take().unwrap_or_default();
        }
        apps.push(app("Orchard Music Player (sample)", "Music", "5.4", None, "winget"));
        apps.push(app("Orchard Printer Driver (sample)", "Printer", "2.8.1", None, ""));
        if changed.contains_key(&new_app().id) {
            apps.push(new_app());
        }
        apps.retain(|package| changed.get(&package.id) != Some(&Action::Uninstall));
        apps
    }

    pub fn action(&self, id: &str, action: Action) -> Outcome {
        let mut known = self.installed();
        known.extend(catalog());
        let found = known.iter().any(|package| package.id == id);
        let success = found && self.mode.load(Ordering::Relaxed) != ON_AND_FAILING;
        if success {
            self.changed_apps().insert(id.to_owned(), action);
        }
        let message = if !found {
            "Choose a sample package to simulate this action."
        } else if !success {
            "Simulated failure. Nothing was changed."
        } else {
            ""
        };
        Outcome {
            success,
            message: message.into(),
            restart_needed: false,
            code: None,
        }
    }

    /// Pretends to run one tool, or with `preview` shows the command a real run would use. Starts no program.
    pub fn run_tool(&self, id: &str, preview: bool) -> Result<SystemResult, String> {
        let tool = TOOLS
            .iter()
            .find(|(_, tool_id, status, _)| *tool_id == Some(id) && *status == READY);
        let Some((_, _, _, command)) = tool else {
            return Err("Refresh the System tab and select an available step.".into());
        };
        let success = preview || self.mode.load(Ordering::Relaxed) != ON_AND_FAILING;
        let output = match (preview, success) {
            (true, _) => (*command).to_owned(),
            (false, true) => format!("Simulated run. Nothing was changed.\n{command}"),
            (false, false) => format!("Simulated failure. Nothing was changed.\n{command}"),
        };
        Ok(SystemResult { success, output })
    }

    fn changed_apps(&self) -> std::sync::MutexGuard<'_, HashMap<String, Action>> {
        // A panic while holding the list can't leave it inconsistent (it's only pushed to or cleared).
        self.changed.lock().unwrap_or_else(|error| error.into_inner())
    }
}

/// Catalog search among the sample apps, as winget would answer: the catalog version, no update.
pub fn search(query: &str) -> Vec<Package> {
    let query = query.trim().to_lowercase();
    let mut found = catalog();
    found.retain(|package| package.name.to_lowercase().contains(&query) || package.id.to_lowercase().contains(&query));
    for package in &mut found {
        if let Some(newest) = package.available.take() {
            package.version = newest;
        }
    }
    found
}

/// The made-up tools, as a Topgrade dry run would list them.
pub fn tools() -> Vec<TopgradeStep> {
    TOOLS
        .iter()
        .map(|(name, id, status, _)| TopgradeStep {
            name: (*name).to_owned(),
            id: id.map(str::to_owned),
            status: (*status).to_owned(),
        })
        .collect()
}

/// The made-up apps with updates. Names say "(sample)" so they can't be mistaken for real ones.
pub fn examples() -> Vec<Package> {
    let apps = [
        ("Orchard Text Editor (sample)", "Editor", "1.0", "1.2"),
        ("Orchard Image Viewer (sample)", "Viewer", "3.1", "3.2"),
        ("Orchard Tools (sample)", "Tools", "Unknown", "2.0"),
    ];
    apps.into_iter()
        .map(|(name, id, version, available)| app(name, id, version, Some(available), "winget"))
        .collect()
}

/// Each sample app shows another case of the question before uninstalling.
pub fn uninstall_facts(id: &str) -> UninstallFacts {
    let is = |name: &str| id == format!("{SAMPLE_ID_PREFIX}{name}");
    UninstallFacts {
        offer: if is("Tools") { Offer::Refused } else { Offer::Yes },
        opens_window: is("Editor"),
        shared: is("Printer"),
    }
}

/// One of them pretends to be running, to see the warning before uninstalling it.
pub fn is_open(id: &str) -> bool {
    id == format!("{SAMPLE_ID_PREFIX}Editor")
}

/// The one Discover finds that isn't installed yet.
fn new_app() -> Package {
    app("Orchard Paint (sample)", "Paint", "1.4", None, "winget")
}

/// Everything Discover can find.
fn catalog() -> Vec<Package> {
    let mut apps = examples();
    apps.push(new_app());
    apps
}

fn app(name: &str, id: &str, version: &str, available: Option<&str>, source: &str) -> Package {
    Package {
        name: name.into(),
        id: format!("{SAMPLE_ID_PREFIX}{id}"),
        version: version.into(),
        available: available.map(str::to_owned),
        source: source.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_returns_only_made_up_catalog_apps() {
        let entries = search("image");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "WinOrchard.Sample.Viewer");
        assert_eq!(entries[0].available, None);
        assert!(search("7-Zip").is_empty());
    }

    #[test]
    fn an_updated_sample_app_leaves_the_list_and_failing_mode_changes_nothing() {
        let sample = Sample::default();
        sample.configure(true, true);
        assert!(!sample.action("WinOrchard.Sample.Editor", Action::Update).success);
        assert_eq!(sample.updates().len(), 3);
        sample.configure(true, false);
        assert!(sample.action("WinOrchard.Sample.Editor", Action::Update).success);
        assert_eq!(sample.updates().len(), 2);
    }

    #[test]
    fn the_installed_list_follows_a_pretend_update_and_install() {
        let sample = Sample::default();
        sample.configure(true, false);
        let version_of = |id: &str| {
            let apps = sample.installed();
            let app = apps.into_iter().find(|app| app.id == format!("{SAMPLE_ID_PREFIX}{id}"));
            app.map(|app| (app.version, app.available))
        };
        assert_eq!(version_of("Editor"), Some(("1.0".into(), Some("1.2".into()))));
        assert_eq!(version_of("Paint"), None);
        sample.action("WinOrchard.Sample.Editor", Action::Update);
        sample.action("WinOrchard.Sample.Paint", Action::Install);
        assert_eq!(version_of("Editor"), Some(("1.2".into(), None)));
        assert_eq!(version_of("Paint"), Some(("1.4".into(), None)));
        sample.action("WinOrchard.Sample.Printer", Action::Uninstall);
        sample.action("WinOrchard.Sample.Editor", Action::Uninstall);
        assert_eq!((version_of("Printer"), version_of("Editor")), (None, None));
    }

    #[test]
    fn a_sample_tool_can_be_previewed_run_and_made_to_fail() {
        let sample = Sample::default();
        sample.configure(true, false);
        assert_eq!(sample.run_tool("sample_rustup", true).unwrap().output, "rustup update");
        assert!(sample.run_tool("sample_rustup", false).unwrap().success);
        sample.configure(true, true);
        assert!(
            sample.run_tool("sample_rustup", true).unwrap().success,
            "a preview still works"
        );
        assert!(!sample.run_tool("sample_rustup", false).unwrap().success);
    }

    #[test]
    fn only_ready_sample_tools_run() {
        let sample = Sample::default();
        assert!(sample.run_tool("sample_containers", false).is_err());
        assert!(sample.run_tool("scoop", false).is_err(), "a real tool's id is refused");
    }

    #[test]
    fn only_sample_ids_are_recognised_as_samples() {
        assert!(is_sample_id("WinOrchard.Sample.Tools"));
        assert!(!is_sample_id("7zip.7zip"));
    }
}
