//! Runs one program, hands over what it prints while it runs, and can end it with everything it started. Used for the
//! tools of the Tools tab (`mod.rs`); `log.rs` turns the output into lines.

use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};

use super::log::Stream;

/// How often the window hears about new output, and how soon Stop is noticed.
pub const BEAT: Duration = Duration::from_millis(100);
/// A program left running in the background, such as a build server, can keep the output open after the tool ended.
const LAST_WORDS: Duration = Duration::from_secs(1);
/// Pieces of output waiting to be read; a tool that prints faster waits.
const MAX_WAITING: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    Succeeded,
    Failed,
    Stopped,
}

/// `write` gets the output as it comes. `beat` is called about ten times a second; the program is ended once it
/// returns true.
pub fn follow(
    command: &mut Command,
    mut write: impl FnMut(Stream, &[u8]),
    mut beat: impl FnMut() -> bool,
) -> std::io::Result<End> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let family = Family::of(&child);
    let output = read_both(&mut child);
    let mut stopped = false;
    let mut last_beat = Instant::now();
    let mut ended: Option<(Instant, bool)> = None;
    loop {
        let next = output.recv_timeout(BEAT);
        if let Ok((stream, bytes)) = &next {
            write(*stream, bytes);
        }
        let closed = matches!(next, Err(RecvTimeoutError::Disconnected));
        if last_beat.elapsed() >= BEAT || closed {
            last_beat = Instant::now();
            if beat() && !stopped && ended.is_none() {
                stopped = true;
                family.end(&mut child);
            }
            if ended.is_none() {
                ended = child.try_wait()?.map(|status| (Instant::now(), status.success()));
            }
        }
        match ended {
            Some((_, succeeded)) if closed => return Ok(how(stopped, succeeded)),
            Some((when, succeeded)) if when.elapsed() >= LAST_WORDS => return Ok(how(stopped, succeeded)),
            // It closed its output but still runs.
            None if closed => std::thread::sleep(BEAT),
            _ => {}
        }
    }
}

fn how(stopped: bool, succeeded: bool) -> End {
    match (stopped, succeeded) {
        (true, _) => End::Stopped,
        (false, true) => End::Succeeded,
        (false, false) => End::Failed,
    }
}

type Piece = (Stream, Vec<u8>);

/// Reads each stream on its own thread, which ends when the stream closes or nobody listens anymore.
fn read_both(child: &mut Child) -> Receiver<Piece> {
    let (sender, receiver) = sync_channel(MAX_WAITING);
    if let Some(output) = child.stdout.take() {
        read(Stream::Output, output, sender.clone());
    }
    if let Some(errors) = child.stderr.take() {
        read(Stream::Errors, errors, sender);
    }
    receiver
}

fn read(stream: Stream, mut from: impl Read + Send + 'static, to: SyncSender<Piece>) {
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(count @ 1..) = from.read(&mut buffer) {
            if to.send((stream, buffer[..count].to_vec())).is_err() {
                return;
            }
        }
    });
}

/// The program and everything it starts, held together by a Windows job. A program that runs as administrator isn't
/// part of it and can't be ended from here.
struct Family(Option<HANDLE>);

impl Family {
    fn of(child: &Child) -> Self {
        // SAFETY: the job's handle is checked and closed in `drop`; the child's handle lives as long as `child`.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Family(None);
            }
            let family = Family(Some(job));
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            // Without this, a tool that starts a program outside the job would fail.
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            );
            if AssignProcessToJobObject(job, child.as_raw_handle()) == 0 {
                return Family(None);
            }
            family
        }
    }

    fn end(&self, child: &mut Child) {
        // Best effort: what already ended can't be ended.
        match self.0 {
            // SAFETY: the handle is open until `drop`.
            Some(job) => unsafe {
                TerminateJobObject(job, 1);
            },
            None => drop(child.kill()),
        }
    }
}

impl Drop for Family {
    fn drop(&mut self) {
        if let Some(job) = self.0 {
            // SAFETY: opened in `of`, closed only here. Closing the job ends nobody in it.
            unsafe { CloseHandle(job) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topgrade::log::Log;
    use std::cell::RefCell;

    fn powershell(script: &str) -> Command {
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        command
    }

    #[test]
    fn output_arrives_while_the_program_runs() {
        let log = RefCell::new(Log::default());
        let mut seen_early = false;
        let script = "[Console]::Out.WriteLine('first'); Start-Sleep 1; [Console]::Error.WriteLine('last'); exit 3";
        let end = follow(
            &mut powershell(script),
            |stream, bytes| log.borrow_mut().write(stream, bytes),
            || {
                seen_early |= log.borrow().whole().lines == ["first"];
                false
            },
        );
        assert_eq!(end.unwrap(), End::Failed);
        assert!(seen_early);
        assert_eq!(log.borrow().whole().lines, ["first", "last"]);
    }

    #[test]
    fn stopping_also_ends_what_the_program_started() {
        let child_id = RefCell::new(String::new());
        let script = "(Start-Process ping '-n 60 127.0.0.1' -WindowStyle Hidden -PassThru).Id; Start-Sleep 60";
        let started = Instant::now();
        let end = follow(
            &mut powershell(script),
            |_, bytes| child_id.borrow_mut().push_str(&String::from_utf8_lossy(bytes)),
            || child_id.borrow().contains('\n'),
        );
        assert_eq!(end.unwrap(), End::Stopped);
        assert!(started.elapsed() < Duration::from_secs(30));
        let id = child_id.borrow().trim().to_owned();
        let list = Command::new("tasklist").args(["/FI", &format!("PID eq {id}")]).output();
        assert!(!String::from_utf8_lossy(&list.unwrap().stdout).contains("PING"));
    }

    #[test]
    fn a_program_left_in_the_background_doesnt_hold_things_up() {
        let started = Instant::now();
        let end = follow(
            Command::new("cmd").args(["/c", "start /b ping -n 20 127.0.0.1"]),
            |_, _| {},
            || false,
        );
        assert_eq!(end.unwrap(), End::Succeeded);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
