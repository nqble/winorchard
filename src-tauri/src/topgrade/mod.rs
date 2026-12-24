//! The System tab's work: finding Topgrade, asking it which tools it can update here (a dry run), previewing one
//! step and running one. Windows-only. Running those the user chose one by one: `runs.rs`. Reading what Topgrade says
//! about its steps is in `steps.rs` and `words.rs`; following a running one in `process.rs` and `log.rs`.
//! Tauri manages one `Topgrade` for the whole app (see `main.rs`); its commands are in `commands/system.rs`.

pub mod log;
pub mod process;
pub mod runs;
pub mod steps;
mod words;

use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde::Serialize;
use specta::Type;

use crate::app_info;
use log::Stream;
use process::End;
use steps::{NEVER_RUN, TopgradeStep};

/// Keeps Topgrade's console window from flashing up (Windows' CREATE_NO_WINDOW).
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BUSY: &str = "Topgrade is already running.";
pub const NOT_OFFERED: &str = "Refresh the System tab and select an available step.";

#[derive(Debug, Serialize, Type)]
pub struct SystemResult {
    pub success: bool,
    pub output: String,
}

#[derive(Default)]
pub struct Topgrade {
    /// Held while Topgrade runs: one Topgrade at a time.
    running: Mutex<()>,
    /// The steps the last dry run offered, by id, with their names. Only these may run, so the window can't ask for any
    /// other step.
    offered: Mutex<BTreeMap<String, String>>,
}

/// topgrade.exe on PATH, or where winget puts the commands of the apps it installs.
pub fn locate() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let winget_links = std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("Microsoft/WinGet/Links"));
    std::env::split_paths(&path)
        .chain(winget_links)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join("topgrade.exe"))
        .find(|file| file.is_file())
}

impl Topgrade {
    /// The tools Topgrade can update on this PC, from a dry run (nothing is changed).
    pub fn find_steps(&self) -> Result<Vec<TopgradeStep>, String> {
        let _running = self.running.try_lock().map_err(|_| BUSY)?;
        let help = run(&["--help"], false)?;
        let known = steps::known_ids(&help.output);
        if known.is_empty() {
            return Err("Could not read the installed Topgrade version’s step list.".into());
        }
        let mut args = vec![
            "--dry-run",
            "--show-skipped",
            "--no-ask-retry",
            "--notify-end",
            "never",
            "--disable",
        ];
        args.extend(NEVER_RUN);
        let report = run(&args, true)?;
        if !steps::has_summary(&report.output) {
            let reason = if report.output.is_empty() {
                "Topgrade returned no summary.".into()
            } else {
                report.output
            };
            return Err(reason);
        }
        let found = steps::from_summary(&report.output, &known);
        *self.offered_steps()? = names_by_id(&found);
        Ok(found)
    }

    /// The commands running this offered step would use. Changes nothing.
    pub fn preview(&self, id: &str) -> Result<SystemResult, String> {
        let _running = self.running.try_lock().map_err(|_| BUSY)?;
        if !self.offered_steps()?.contains_key(id) {
            return Err(NOT_OFFERED.into());
        }
        let mut result = run(&step_args(id, true), true)?;
        if result.success {
            result.output = planned_commands(&result.output).unwrap_or(result.output);
        }
        Ok(result)
    }

    /// The offered steps among `ids`, each once, with their names.
    pub fn chosen(&self, ids: &[String]) -> Result<Vec<(String, String)>, String> {
        let offered = self.offered_steps()?;
        let mut chosen: Vec<(String, String)> = Vec::new();
        for id in ids {
            let name = offered.get(id).ok_or(NOT_OFFERED)?;
            if !chosen.iter().any(|(other, _)| other == id) {
                chosen.push((id.clone(), name.clone()));
            }
        }
        Ok(chosen)
    }

    /// Runs one offered step. `write` and `beat`: see `process::follow`.
    pub fn run_tool(
        &self,
        id: &str,
        write: impl FnMut(Stream, &[u8]),
        beat: impl FnMut() -> bool,
    ) -> Result<End, String> {
        let _running = self.running.try_lock().map_err(|_| BUSY)?;
        let mut command = command(&step_args(id, false), true)?;
        process::follow(&mut command, write, beat).map_err(could_not_start)
    }

    fn offered_steps(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, String>>, String> {
        self.offered
            .lock()
            .map_err(|_| "Topgrade step list unavailable.".to_owned())
    }
}

/// A preview differs from the run only in `--dry-run`: with other arguments it could show other commands.
fn step_args(id: &str, preview: bool) -> Vec<&str> {
    let mut args = vec![
        "--only",
        id,
        "--yes",
        "--no-ask-retry",
        "--notify-end",
        "never",
        "--disable",
        "self_update",
    ];
    if preview {
        args.push("--dry-run");
    }
    args
}

/// The commands a dry run lists ("Dry running: …"), one per line; `None` when it lists none.
fn planned_commands(output: &str) -> Option<String> {
    let commands: Vec<&str> = output.lines().filter_map(words::planned_command).collect();
    (!commands.is_empty()).then(|| commands.join("\n"))
}

/// Several names can belong to one step: `vim` also updates Neovim.
fn names_by_id(found: &[TopgradeStep]) -> BTreeMap<String, String> {
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for step in found {
        let Some(id) = &step.id else {
            continue;
        };
        names
            .entry(id.clone())
            .and_modify(|name| *name = format!("{name}, {}", step.name))
            .or_insert_with(|| step.name.clone());
    }
    names
}

/// Runs Topgrade to its end and collects what it printed.
fn run(args: &[&str], isolated: bool) -> Result<SystemResult, String> {
    let result = command(args, isolated)?.output().map_err(could_not_start)?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    Ok(SystemResult {
        success: result.status.success(),
        output: format!("{stdout}\n{stderr}").trim().to_owned(),
    })
}

fn could_not_start(error: std::io::Error) -> String {
    format!("Could not start Topgrade: {error}")
}

/// Topgrade with these arguments. With `isolated`, an empty config file keeps the user's Topgrade config from adding
/// its own commands to what WinOrchard asked for.
fn command(args: &[&str], isolated: bool) -> Result<Command, String> {
    let executable = locate().ok_or("Topgrade was not found on PATH.")?;
    let mut command = Command::new(executable);
    command.args(args);
    if isolated {
        command.arg("--config").arg(empty_config()?);
    }
    command
        .env("NO_COLOR", "1")
        .env("TOPGRADE_NO_SELF_UPGRADE", "true")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    Ok(command)
}

fn empty_config() -> Result<PathBuf, String> {
    let folder = app_info::data_dir();
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let file = folder.join("winorchard-topgrade.toml");
    std::fs::write(&file, "# WinOrchard runs only the selected Topgrade steps.\n")
        .map_err(|error| error.to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_shows_only_the_commands_it_would_run() {
        let output = "== npm ==\nDry running: npm update -g\nsomething else\n  Dry running: pnpm update -g";
        assert_eq!(
            planned_commands(output).as_deref(),
            Some("npm update -g\npnpm update -g")
        );
        assert_eq!(planned_commands("nothing planned"), None);
    }

    /// Topgrade lists `store updates` without `--yes`, but runs `store updates --apply` with it.
    #[test]
    fn a_preview_is_asked_for_exactly_as_the_run() {
        let mut preview = step_args("microsoft_store", true);
        assert_eq!(preview.pop(), Some("--dry-run"));
        assert_eq!(preview, step_args("microsoft_store", false));
    }

    #[test]
    fn only_offered_steps_can_run() {
        let topgrade = Topgrade::default();
        assert_eq!(topgrade.preview("node").unwrap_err(), NOT_OFFERED);
        assert_eq!(topgrade.chosen(&["node".into()]).unwrap_err(), NOT_OFFERED);
    }

    /// Vim, Neovim and voom are three names in Topgrade's report, but one step.
    #[test]
    fn a_step_with_several_names_runs_once() {
        let step = |name: &str, id: &str| TopgradeStep {
            name: name.into(),
            id: Some(id.into()),
            status: steps::READY.into(),
        };
        let topgrade = Topgrade::default();
        *topgrade.offered_steps().unwrap() = names_by_id(&[step("vim", "vim"), step("Neovim", "vim")]);
        let chosen = topgrade.chosen(&["vim".into(), "vim".into()]).unwrap();
        assert_eq!(chosen, [("vim".to_owned(), "vim, Neovim".to_owned())]);
    }
}
