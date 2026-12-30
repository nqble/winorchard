//! Updating command-line tools through Topgrade, the Tools tab's work: finding Topgrade, asking it which tools it can
//! update here (a dry run), previewing one and running one. Windows-only. The queue updates them, through `logs.rs`.
//! Reading what Topgrade says about its steps is in `steps.rs` and `words.rs`; following a running one in `process.rs`
//! and `log.rs`. Tauri manages one `Topgrade` for the whole app (see `main.rs`); its commands are in `commands/tools.rs`.

pub mod log;
pub mod logs;
pub mod process;
pub mod steps;
mod words;

use std::collections::BTreeSet;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, TryLockError};

use serde::Serialize;
use specta::Type;

use crate::app_info;
use log::Stream;
use process::End;
use steps::TopgradeStep;

/// Keeps Topgrade's console window from flashing up (Windows' CREATE_NO_WINDOW).
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BUSY: &str = "Topgrade is already running.";
pub const NOT_OFFERED: &str = "Look for tools again, then choose one from the list.";
/// Topgrade checks its steps one after another, which takes 10 seconds and more. Four dry runs at once, each with a
/// share of the steps, take about a third; more gain nothing, because then the slowest step sets the time.
const DRY_RUNS: usize = 4;
/// The `source` of a tool in the queue, where an app has "winget" or "msstore".
pub const SOURCE: &str = "topgrade";

#[derive(Debug, Serialize, Type)]
pub struct SystemResult {
    pub success: bool,
    pub output: String,
}

#[derive(Default)]
pub struct Topgrade {
    /// Held while Topgrade runs: one Topgrade at a time.
    running: Mutex<()>,
    /// The step ids the last dry run offered. Only these may run, so the window can't ask for any other step.
    offered: Mutex<BTreeSet<String>>,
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
        let mut found = Vec::new();
        for report in dry_runs(&steps::shares(&known, DRY_RUNS)) {
            found.extend(steps::from_summary(&report?, &known));
        }
        steps::sort(&mut found);
        *self.offered_steps()? = found.iter().filter_map(|step| step.id.clone()).collect();
        Ok(found)
    }

    /// The commands running this offered step would use. Changes nothing, so it can run beside another tool's update.
    pub fn preview(&self, id: &str) -> Result<SystemResult, String> {
        if !self.offered_steps()?.contains(id) {
            return Err(NOT_OFFERED.into());
        }
        let mut result = run(&step_args(id, true), true)?;
        if result.success {
            result.output = planned_commands(&result.output).unwrap_or(result.output);
        }
        Ok(result)
    }

    /// Runs one offered step. `write` and `beat`: see `process::follow`.
    pub fn run_tool(
        &self,
        id: &str,
        write: impl FnMut(Stream, &[u8]),
        mut beat: impl FnMut() -> bool,
    ) -> Result<End, String> {
        if !self.offered_steps()?.contains(id) {
            return Err(NOT_OFFERED.into());
        }
        // Looking for tools may still be going on, and Stop has to work meanwhile.
        let _running = loop {
            match self.running.try_lock() {
                Ok(running) => break running,
                // It guards nothing a panic could break.
                Err(TryLockError::Poisoned(error)) => break error.into_inner(),
                Err(TryLockError::WouldBlock) if beat() => return Ok(End::Stopped),
                Err(TryLockError::WouldBlock) => std::thread::sleep(process::BEAT),
            }
        };
        let mut command = command(&step_args(id, false), true)?;
        process::follow(&mut command, write, beat).map_err(could_not_start)
    }

    fn offered_steps(&self) -> Result<std::sync::MutexGuard<'_, BTreeSet<String>>, String> {
        self.offered
            .lock()
            .map_err(|_| "Topgrade step list unavailable.".to_owned())
    }
}

/// What a dry run of each share of the steps reports, all at the same time.
fn dry_runs(shares: &[Vec<&str>]) -> Vec<Result<String, String>> {
    std::thread::scope(|scope| {
        let runs: Vec<_> = shares.iter().map(|ids| scope.spawn(|| dry_run(ids))).collect();
        runs.into_iter()
            .map(|run| run.join().unwrap_or_else(|_| Err("Topgrade's check stopped.".into())))
            .collect()
    })
}

fn dry_run(ids: &[&str]) -> Result<String, String> {
    let mut args = vec![
        "--dry-run",
        "--show-skipped",
        "--no-ask-retry",
        "--notify-end",
        "never",
        "--only",
    ];
    args.extend(ids);
    let report = run(&args, true)?.output;
    if steps::has_summary(&report) {
        Ok(report)
    } else if report.is_empty() {
        Err("Topgrade returned no summary.".into())
    } else {
        Err(report)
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
    fn a_tool_that_waits_for_the_look_to_end_can_be_stopped() {
        let topgrade: &'static Topgrade = Box::leak(Box::default());
        topgrade.offered.lock().unwrap().insert("made up".into());
        // Never let go of, so nothing is ever started here.
        std::mem::forget(topgrade.running.lock().unwrap());
        let (tell, ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || tell.send(topgrade.run_tool("made up", |_, _| {}, || true)));
        let end = ended.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(end, Ok(Ok(End::Stopped)));
    }

    #[test]
    fn only_offered_steps_can_run() {
        let topgrade = Topgrade::default();
        assert_eq!(topgrade.preview("node").unwrap_err(), NOT_OFFERED);
        assert_eq!(topgrade.run_tool("node", |_, _| {}, || false).unwrap_err(), NOT_OFFERED);
    }
}
