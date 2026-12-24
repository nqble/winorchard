//! The logs of the tools the queue updated, and ending the running one. The queue calls `update` like it calls winget
//! for an app; the window gets a running tool's log bit by bit as `ToolPrinted`. Running one tool: `mod.rs`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use super::Topgrade;
use super::log::{Log, LogPart, Stream};
use super::process::End;
use crate::debug;
use crate::sample::Sample;
use crate::winget::Outcome;

/// New output of the running tool.
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ToolPrinted {
    pub id: String,
    pub part: LogPart,
}

/// Tauri manages one `ToolLogs` for the whole app (see `main.rs`).
#[derive(Default)]
pub struct ToolLogs {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Each tool's last run.
    logs: BTreeMap<String, Log>,
    running: Option<String>,
    /// The running tool has to end now.
    end_now: bool,
}

impl State {
    fn begin(&mut self, id: &str) {
        self.logs.entry(id.to_owned()).or_default().start_over();
        self.running = Some(id.to_owned());
        self.end_now = false;
    }

    /// Only the tool the user meant: it may have finished meanwhile.
    fn end(&mut self, id: &str) {
        self.end_now |= self.running.as_deref() == Some(id);
    }
}

impl ToolLogs {
    /// What a tool printed in its last run, or so far.
    pub fn of(&self, id: &str) -> Option<LogPart> {
        self.lock().logs.get(id).map(Log::whole)
    }

    pub fn end(&self, id: &str) {
        self.lock().end(id);
    }

    /// Updates one tool and waits until it is done.
    pub fn update(&self, app: &AppHandle, id: &str) -> Outcome {
        let started = Instant::now();
        self.lock().begin(id);
        self.send(app, id);
        let end = self.run(app, id).unwrap_or_else(|error| {
            self.write(id, Stream::Errors, error.as_bytes());
            End::Failed
        });
        self.send(app, id);
        self.lock().running = None;
        let line = format!("Tool {id}: {end:?} in {:.1} s", started.elapsed().as_secs_f64());
        if end == End::Failed {
            debug::problem(&line);
        } else {
            debug::log(&line);
        }
        outcome(end)
    }

    fn run(&self, app: &AppHandle, id: &str) -> Result<End, String> {
        let write = |stream, bytes: &[u8]| self.write(id, stream, bytes);
        let beat = || {
            self.send(app, id);
            self.lock().end_now
        };
        let sample = app.state::<Sample>();
        if sample.active() {
            sample.run_tool(id, write, beat)
        } else {
            app.state::<Arc<Topgrade>>().run_tool(id, write, beat)
        }
    }

    fn write(&self, id: &str, stream: Stream, bytes: &[u8]) {
        if let Some(log) = self.lock().logs.get_mut(id) {
            log.write(stream, bytes);
        }
    }

    fn send(&self, app: &AppHandle, id: &str) {
        let part = self.lock().logs.get_mut(id).and_then(Log::next_part);
        let Some(part) = part else {
            return;
        };
        // Not logged when it fails: it could happen ten times a second, and the window can ask for the whole log.
        let _ = ToolPrinted {
            id: id.to_owned(),
            part,
        }
        .emit(app);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Nothing here can be left half-changed by a panic, so a poisoned lock is still good.
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }
}

/// The queue knows no "stopped": to the user it is a tool that isn't updated and can be tried again.
fn outcome(end: End) -> Outcome {
    let message = match end {
        End::Succeeded => "",
        End::Failed => "The update failed.",
        End::Stopped => "Stopped. It may be left half updated.",
    };
    Outcome {
        success: end == End::Succeeded,
        message: message.into(),
        restart_needed: false,
        code: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_running_tool_can_be_ended() {
        let mut state = State::default();
        state.begin("scoop");
        state.end("node");
        assert!(!state.end_now, "node isn't running");
        state.end("scoop");
        assert!(state.end_now);
        state.begin("node");
        assert!(!state.end_now, "the next one runs");
    }

    #[test]
    fn a_stopped_tool_counts_as_not_updated() {
        assert!(outcome(End::Succeeded).success);
        assert!(!outcome(End::Failed).success);
        let stopped = outcome(End::Stopped);
        assert!(!stopped.success && stopped.message.contains("half updated"));
    }
}
