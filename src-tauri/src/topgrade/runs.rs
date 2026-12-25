//! Updating the tools the user chose on the System tab, one after another on a thread of its own, so it carries on
//! whatever the window does. The window gets every change as `ToolRunsChanged` and the running tool's log bit by bit
//! as `ToolPrinted`; `commands/system.rs` holds what it can ask for. Running one tool: `mod.rs`.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RunState {
    Waiting,
    Running,
    Done,
    Failed,
    /// The user ended it halfway.
    Stopped,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ToolRun {
    pub id: String,
    pub name: String,
    pub state: RunState,
}

/// The tools of this run, or of the last one until the next begins.
#[derive(Debug, Clone, Default, Serialize, Type)]
pub struct ToolRunsView {
    /// Goes up with every change, so the window can tell which of two answers is newer.
    pub revision: u32,
    /// In the order they run.
    pub items: Vec<ToolRun>,
    pub running: bool,
    /// The user asked to stop after the running tool.
    pub stopping: bool,
}

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ToolRunsChanged(pub ToolRunsView);

/// New output of the running tool.
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ToolPrinted {
    pub id: String,
    pub part: LogPart,
}

/// Tauri manages one `ToolRuns` for the whole app (see `main.rs`).
#[derive(Default)]
pub struct ToolRuns {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    view: ToolRunsView,
    logs: BTreeMap<String, Log>,
    /// The running tool has to end now.
    end_current: bool,
}

impl State {
    /// Starts a new run, unless one is going on. `tools`: id and name.
    fn start(&mut self, tools: Vec<(String, String)>) -> bool {
        if self.view.running || tools.is_empty() {
            return false;
        }
        self.logs.clear();
        self.view.running = true;
        self.view.stopping = false;
        self.view.items = tools
            .into_iter()
            .map(|(id, name)| ToolRun {
                id,
                name,
                state: RunState::Waiting,
            })
            .collect();
        true
    }

    /// The next tool, now running, or the end of the run.
    fn next(&mut self) -> Option<String> {
        self.end_current = false;
        let waiting = self.view.items.iter_mut().find(|item| item.state == RunState::Waiting);
        let Some(item) = waiting else {
            self.view.running = false;
            self.view.stopping = false;
            return None;
        };
        item.state = RunState::Running;
        Some(item.id.clone())
    }

    /// The running tool finishes; the ones after it leave the run.
    fn stop_after_current(&mut self) {
        self.view.stopping = self.view.running;
        self.view.items.retain(|item| item.state != RunState::Waiting);
    }

    /// Only the running tool can be ended, and only the one the user meant: it may have finished meanwhile.
    fn end_tool(&mut self, id: &str) {
        self.end_current |= self.running_tool().is_some_and(|item| item.id == id);
    }

    fn finish(&mut self, end: End) {
        if let Some(item) = self.running_tool() {
            item.state = match end {
                End::Succeeded => RunState::Done,
                End::Failed => RunState::Failed,
                End::Stopped => RunState::Stopped,
            };
        }
    }

    fn running_tool(&mut self) -> Option<&mut ToolRun> {
        self.view.items.iter_mut().find(|item| item.state == RunState::Running)
    }
}

impl ToolRuns {
    pub fn view(&self) -> ToolRunsView {
        self.lock().view.clone()
    }

    pub fn is_running(&self) -> bool {
        self.lock().view.running
    }

    pub fn log(&self, id: &str) -> Option<LogPart> {
        self.lock().logs.get(id).map(Log::whole)
    }

    pub fn start(self: &Arc<Self>, app: &AppHandle, tools: Vec<(String, String)>) {
        if self.change(app, |state| state.start(tools)) {
            let (runs, app) = (Arc::clone(self), app.clone());
            std::thread::spawn(move || {
                while let Some(id) = runs.change(&app, State::next) {
                    let end = runs.run(&app, &id);
                    runs.change(&app, |state| state.finish(end));
                }
            });
        }
    }

    pub fn stop_after_current(&self, app: &AppHandle) {
        self.change(app, State::stop_after_current);
    }

    pub fn end_tool(&self, id: &str) {
        self.lock().end_tool(id);
    }

    /// Forgets a finished run.
    pub fn clear(&self, app: &AppHandle) {
        self.change(app, |state| {
            if !state.view.running {
                state.view.items.clear();
                state.logs.clear();
            }
        });
    }

    fn run(&self, app: &AppHandle, id: &str) -> End {
        let started = Instant::now();
        let write = |stream, bytes: &[u8]| self.write(id, stream, bytes);
        let beat = || {
            self.send_output(app, id);
            self.lock().end_current
        };
        let sample = app.state::<Sample>();
        let result = if sample.active() {
            sample.run_tool(id, write, beat)
        } else {
            app.state::<Arc<Topgrade>>().run_tool(id, write, beat)
        };
        let end = result.unwrap_or_else(|error| {
            self.write(id, Stream::Errors, error.as_bytes());
            End::Failed
        });
        self.send_output(app, id);
        let line = format!("Tool {id}: {end:?} in {:.1} s", started.elapsed().as_secs_f64());
        if end == End::Failed {
            debug::problem(&line);
        } else {
            debug::log(&line);
        }
        end
    }

    fn write(&self, id: &str, stream: Stream, bytes: &[u8]) {
        let mut state = self.lock();
        state.logs.entry(id.to_owned()).or_default().write(stream, bytes);
    }

    fn send_output(&self, app: &AppHandle, id: &str) {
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

    fn change<T>(&self, app: &AppHandle, edit: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.lock();
        let result = edit(&mut state);
        state.view.revision += 1;
        let view = state.view.clone();
        // Not held while the window is told: its own calls need it too.
        drop(state);
        if let Err(error) = ToolRunsChanged(view).emit(app) {
            debug::problem(&format!("Couldn't tell the window about the tools: {error}"));
        }
        result
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Nothing here can be left half-changed by a panic, so a poisoned lock is still good.
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started() -> State {
        let mut state = State::default();
        let tools = ["scoop", "node", "rustup"].map(|id| (id.to_owned(), id.to_uppercase()));
        assert!(state.start(tools.into()));
        assert_eq!(state.next().as_deref(), Some("scoop"));
        state
    }

    fn states(state: &State) -> Vec<RunState> {
        state.view.items.iter().map(|item| item.state).collect()
    }

    #[test]
    fn tools_run_one_after_another_whatever_happens_to_one() {
        let mut state = started();
        state.finish(End::Failed);
        assert_eq!(state.next().as_deref(), Some("node"));
        assert_eq!(states(&state), [RunState::Failed, RunState::Running, RunState::Waiting]);
    }

    #[test]
    fn a_second_run_waits_for_the_first() {
        assert!(!started().start(vec![("node".into(), "npm".into())]));
    }

    #[test]
    fn stopping_lets_the_running_tool_finish_and_drops_the_rest() {
        let mut state = started();
        state.stop_after_current();
        assert!(state.view.stopping && state.view.running);
        state.finish(End::Succeeded);
        assert_eq!(state.next(), None);
        assert_eq!(states(&state), [RunState::Done]);
        assert!(!state.view.running && !state.view.stopping);
    }

    #[test]
    fn only_the_tool_the_user_meant_is_ended() {
        let mut state = started();
        state.end_tool("node");
        assert!(!state.end_current, "node hasn't started");
        state.end_tool("scoop");
        assert!(state.end_current);
        state.finish(End::Stopped);
        state.next();
        assert!(!state.end_current, "the next one runs");
    }
}
