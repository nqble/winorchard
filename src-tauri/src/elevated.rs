//! One PowerShell process with administrator rights for a whole batch: Windows asks once (one UAC prompt) instead of
//! once per installer. Windows only.
//!
//! Safety: the apps it may update are fixed when it starts. They travel inside the script itself as base64 data
//! (never pasted in as code), and Windows shows the prompt for that exact script. WinOrchard then only says which of
//! those apps to do next, through a private pipe (`pipe.rs`); an id outside the list is refused. It can only update,
//! never install, and it quits when WinOrchard closes, because the pipe closes too. PowerShell itself has to come from
//! a folder only administrators can change (`powershell::protected_executable`).
//!
//! `delete_shared_shortcuts` asks separately, and its script only deletes shortcuts in Windows' two shared folders.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::pipe::{Line, Listener};
use crate::winget::{self, Outcome, Package};
use crate::{debug, powershell};

/// Windows' "the user said No" error from the UAC prompt.
const ERROR_CANCELLED: u32 = 1223;
/// Importing winget's module takes a few seconds; after this long the helper is given up on.
const READY_TIMEOUT: Duration = Duration::from_secs(60);
/// Deleting a few shortcuts takes a moment; PowerShell's own start is most of it.
const DELETE_TIMEOUT_MS: u32 = 60_000;
/// WinOrchard is already listening when the helper starts.
const CONNECT_TIMEOUT_MS: u32 = 10_000;
const POLL_INTERVAL: Duration = Duration::from_millis(250);
/// The longest winget id the helper accepts (winget's own limit is 128).
const MAX_ID_LENGTH: usize = 128;

/// How asking for administrator rights ended.
pub enum Start {
    Ready(Helper),
    /// The user said No (or closed the prompt).
    Declined,
    Failed(String),
}

pub struct Helper {
    line: Line,
    process: ProcessHandle,
    allowed: HashSet<String>,
}

/// The helper's process handle. Only this module uses it, from one thread at a time.
struct ProcessHandle(HANDLE);
unsafe impl Send for ProcessHandle {}

impl ProcessHandle {
    fn has_exited(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// One allowed app as the script receives it.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Allowed<'a> {
    id: &'a str,
    source: &'a str,
}

/// What the helper answers for each app.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawResult {
    status: String,
    reboot: bool,
    message: Option<String>,
    code: Option<String>,
    /// The installer's own exit code; 0 when it had none.
    exit: Option<u32>,
}

impl RawResult {
    fn into_outcome(self) -> Outcome {
        if self.status == "Refused" {
            return failure(self.message.unwrap_or_default());
        }
        winget::outcome(&self.status, self.reboot, self.code, self.exit, self.message.as_deref())
    }
}

/// Only plain winget ids from the winget catalog go to the helper: letters, digits and `. _ + -`.
pub fn can_cover(package: &Package) -> bool {
    let id = &package.id;
    let plain = id.len() <= MAX_ID_LENGTH
        && id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c));
    plain && package.source.eq_ignore_ascii_case("winget")
}

impl Helper {
    /// Shows the UAC prompt and waits until the helper is ready. Blocks: call it from a worker thread.
    pub fn start(packages: &[Package]) -> Start {
        let allowed: Vec<Allowed> = packages
            .iter()
            .filter(|p| can_cover(p))
            .map(|p| Allowed {
                id: &p.id,
                source: &p.source,
            })
            .collect();
        if allowed.is_empty() {
            return Start::Failed("No apps the helper can update".into());
        }
        let name = unique_name();
        let listener = match Listener::new(&name) {
            Ok(listener) => listener,
            Err(error) => return Start::Failed(error.to_string()),
        };
        let process = match run_as_administrator(&helper_script(&allowed, &name)) {
            Ok(process) => process,
            Err(start) => return start,
        };
        let ids = allowed.iter().map(|a| a.id.to_string()).collect();
        wait_until_ready(listener, process, ids)
    }

    /// True when it stopped by itself, such as when an installer closed every PowerShell.
    pub fn has_ended(&self) -> bool {
        self.process.has_exited()
    }

    pub fn covers(&self, id: &str) -> bool {
        self.allowed.contains(id)
    }

    /// Asks the helper to update these apps at the same time and waits for every answer, in the same order.
    /// Blocks: call it from a worker thread.
    pub fn update_many(&mut self, ids: &[String]) -> Vec<Outcome> {
        let started = Instant::now();
        let stopped = || {
            ids.iter()
                .map(|_| failure("The administrator helper stopped unexpectedly.".into()))
                .collect::<Vec<_>>()
        };
        let Ok(request) = serde_json::to_string(ids) else {
            return stopped();
        };
        if self.line.send(&request).is_err() {
            return stopped();
        }
        let mut outcomes = Vec::with_capacity(ids.len());
        for _ in ids {
            match self.line.receive() {
                Ok(answer) => outcomes.push(read_answer(&answer)),
                Err(_) => {
                    outcomes.extend(stopped().into_iter().take(ids.len() - outcomes.len()));
                    break;
                }
            }
        }
        let seconds = started.elapsed().as_secs_f64();
        for (id, outcome) in ids.iter().zip(&outcomes) {
            debug::log(&format!("[admin] update {id}: {} in {seconds:.1} s", describe(outcome)));
            if !outcome.success {
                debug::problem(&format!("[admin] update {id}: {}", outcome.message));
            }
        }
        outcomes
    }
}

impl Drop for Helper {
    /// The pipe closes with it, and the helper quits.
    fn drop(&mut self) {
        debug::log("Administrator helper closed");
    }
}

fn wait_until_ready(listener: Listener, process: ProcessHandle, allowed: HashSet<String>) -> Start {
    let started = Instant::now();
    while !listener.is_connected().unwrap_or(false) {
        if process.has_exited() || started.elapsed() > READY_TIMEOUT {
            return Start::Failed("The administrator helper didn't start".into());
        }
        thread::sleep(POLL_INTERVAL);
    }
    let greeting = listener.into_line().and_then(|mut line| Ok((line.receive()?, line)));
    let (is_admin, line) = match greeting {
        Ok(greeting) => greeting,
        Err(error) => return Start::Failed(error.to_string()),
    };
    let seconds = started.elapsed().as_secs_f64();
    debug::log(&format!(
        "Administrator helper ready for {} apps in {seconds:.1} s (administrator: {})",
        allowed.len(),
        is_admin.to_lowercase()
    ));
    Start::Ready(Helper { line, process, allowed })
}

fn read_answer(text: &str) -> Outcome {
    match serde_json::from_str::<RawResult>(text) {
        Ok(raw) => raw.into_outcome(),
        Err(_) => failure("The administrator helper gave an answer WinOrchard couldn't read.".into()),
    }
}

fn failure(message: String) -> Outcome {
    Outcome {
        success: false,
        message,
        restart_needed: false,
        code: None,
    }
}

fn describe(outcome: &Outcome) -> String {
    match (outcome.success, outcome.restart_needed) {
        (true, true) => "Ok (restart needed)".into(),
        (true, false) => "Ok".into(),
        (false, _) => "not done".into(),
    }
}

/// Deletes shortcuts from the desktop and Start menu that all accounts share, after one UAC prompt. If the user says No,
/// they stay. Blocks: call it from a worker thread.
pub fn delete_shared_shortcuts(files: &[PathBuf]) {
    let Ok(process) = run_as_administrator(&delete_script(files)) else {
        return;
    };
    // SAFETY: the handle stays open until `process` is dropped.
    unsafe { WaitForSingleObject(process.0, DELETE_TIMEOUT_MS) };
    for file in files {
        if file.exists() {
            debug::problem(&format!("The shared shortcut {} is still there", file.display()));
        } else {
            debug::log(&format!("Removed the new shared shortcut {}", file.display()));
        }
    }
}

/// The list goes in as base64, one path per line. The script checks each path itself: only a shortcut inside the
/// shared desktop or Start menu is deleted, then its folder if that is empty.
fn delete_script(files: &[PathBuf]) -> String {
    let list: Vec<_> = files.iter().map(|file| file.to_string_lossy()).collect();
    format!(
        "$roots=@('CommonDesktopDirectory','CommonStartMenu' | ForEach-Object {{[Environment]::GetFolderPath($_)+'\\'}});\
         $files=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')) -split \"`n\";\
         foreach($file in $files){{\
          $path=[IO.Path]::GetFullPath($file);\
          $shared=$roots | Where-Object {{$path.StartsWith($_,'OrdinalIgnoreCase')}};\
          if(-not $shared -or [IO.Path]::GetExtension($path) -notin '.lnk','.url'){{continue}};\
          Remove-Item -LiteralPath $path -Force -EA SilentlyContinue;\
          $folder=Split-Path $path;\
          if((Split-Path $folder -Leaf) -notin 'Programs','Start Menu','Desktop' -and -not (Get-ChildItem -LiteralPath $folder -Force)){{\
           Remove-Item -LiteralPath $folder -EA SilentlyContinue}}\
         }}",
        BASE64.encode(list.join("\n"))
    )
}

/// The helper's script. Data (the allow-list, the pipe's name) goes in as base64 and is decoded inside the script, so
/// nothing in an app's id can change what the script does. It first says whether it has administrator rights, then
/// takes one JSON array of ids per line and starts one background job per allowed id, so their downloads and installs
/// can overlap; one answer line per id comes back in the same order. `Anonymous`: WinOrchard's end of the pipe can't
/// borrow the helper's rights.
fn helper_script(allowed: &[Allowed], pipe: &str) -> String {
    let encode = |text: &str| BASE64.encode(text.as_bytes());
    let allowed_json = serde_json::to_string(allowed).unwrap_or_default();
    format!(
        "$ErrorActionPreference='Stop';Import-Module Microsoft.WinGet.Client;\
         function D($s){{[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($s))}};\
         $allowed=@(ConvertFrom-Json (D '{allowed}') | ForEach-Object {{$_}});\
         $pipe=[IO.Pipes.NamedPipeClientStream]::new('.',(D '{pipe}'),[IO.Pipes.PipeDirection]::InOut,\
          [IO.Pipes.PipeOptions]::None,[Security.Principal.TokenImpersonationLevel]::Anonymous);\
         $pipe.Connect({CONNECT_TIMEOUT_MS});$utf8=[Text.UTF8Encoding]::new($false);\
         $in=[IO.StreamReader]::new($pipe,$utf8);$answer=[IO.StreamWriter]::new($pipe,$utf8);\
         $answer.AutoFlush=$true;$answer.NewLine=\"`n\";\
         $update={{param($id,$source) try{{Import-Module Microsoft.WinGet.Client;\
          $h=@{{Id=$id;MatchOption='Equals';Mode='Silent'}};if($source){{$h.Source=$source}};\
          $r=Update-WinGetPackage @h;$c=if($r.ExtendedErrorCode){{'0x{{0:X8}}' -f $r.ExtendedErrorCode.HResult}}else{{''}};\
          [pscustomobject]@{{Id=$id;Status=[string]$r.Status;Reboot=[bool]$r.RebootRequired;Code=$c;\
           Exit=[uint32]$r.InstallerErrorCode;Message=[string]$r.ExtendedErrorCode.Message}}\
         }}catch{{[pscustomobject]@{{Id=$id;Status='Error';Reboot=$false;Code='';Exit=[uint32]0;Message=$_.Exception.Message}}}}}};\
         $answer.WriteLine(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator));\
         while($null -ne ($line=$in.ReadLine())){{\
          $ids=@($line | ConvertFrom-Json | ForEach-Object {{$_}});$jobs=@();\
          foreach($id in $ids){{\
           $a=$allowed | Where-Object {{$_.Id -ceq $id}} | Select-Object -First 1;\
           if($a){{$jobs+=@{{Id=$id;Job=(Start-Job -ScriptBlock $update -ArgumentList $a.Id,$a.Source)}}}}\
           else{{$jobs+=@{{Id=$id;Refused='Not in this batch'}}}}\
          }};\
          foreach($entry in $jobs){{\
           if($entry.Refused){{$out=[pscustomobject]@{{Id=$entry.Id;Status='Refused';Reboot=$false;Message=$entry.Refused;Code='';Exit=0}}}}\
           else{{$got=@(Receive-Job -Job $entry.Job -Wait -AutoRemoveJob -ErrorAction SilentlyContinue);\
            $out=if($got.Count -gt 0 -and $got[$got.Count-1].PSObject.Properties['Status']){{$got[$got.Count-1]}}else{{[pscustomobject]@{{Id=$entry.Id;Status='Error';Reboot=$false;Message='The administrator helper gave an answer WinOrchard couldn''t read.';Code='';Exit=0}}}}}};\
           $answer.WriteLine(($out|ConvertTo-Json -Compress))\
          }}\
         }};Get-Job | Stop-Job -ErrorAction SilentlyContinue;Get-Job | Remove-Job -Force -ErrorAction SilentlyContinue",
        allowed = encode(&allowed_json),
        pipe = encode(pipe),
    )
}

/// Starts PowerShell with "Run as administrator", which shows the UAC prompt.
fn run_as_administrator(script: &str) -> Result<ProcessHandle, Start> {
    // -EncodedCommand takes the script as base64 of UTF-16LE.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let parameters = format!(
        "-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}",
        BASE64.encode(utf16)
    );
    let file = wide(powershell::protected_executable().as_os_str());
    let verb = wide(OsStr::new("runas"));
    let parameters = wide(OsStr::new(&parameters));

    // SAFETY: an all-zero SHELLEXECUTEINFOW is valid (null pointers, no flags); the strings outlive the call.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = parameters.as_ptr();
    info.nShow = SW_HIDE;

    if unsafe { ShellExecuteExW(&mut info) } != 0 && !info.hProcess.is_null() {
        return Ok(ProcessHandle(info.hProcess));
    }
    let error = unsafe { GetLastError() };
    if error == ERROR_CANCELLED {
        debug::log("Administrator helper: the user said No to the Windows prompt");
        return Err(Start::Declined);
    }
    debug::problem(&format!("Administrator helper failed to start (error {error})"));
    Err(Start::Failed(format!("Windows error {error}")))
}

/// A null-terminated UTF-16 string, as Windows' API wants.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// A pipe name no other batch uses: the time in nanoseconds and WinOrchard's process id.
fn unique_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("winorchard-{nanos:x}-{}", std::process::id())
}

#[cfg(test)]
impl Helper {
    /// A helper played by a test: `process` stands in for PowerShell. The other end of the pipe comes back too.
    pub fn for_test(process: std::process::Child, id: &str) -> (Self, std::fs::File) {
        use std::os::windows::io::IntoRawHandle;
        let name = unique_name();
        let listener = Listener::new(&name).unwrap();
        let path = format!(r"\\.\pipe\{name}");
        let other_end = std::fs::File::options().read(true).write(true).open(path).unwrap();
        assert!(listener.is_connected().unwrap());
        let helper = Helper {
            line: listener.into_line().unwrap(),
            process: ProcessHandle(process.into_raw_handle()),
            allowed: HashSet::from([id.to_string()]),
        };
        (helper, other_end)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn package(id: &str, source: &str) -> Package {
        Package {
            name: id.into(),
            id: id.into(),
            version: "1".into(),
            available: Some("2".into()),
            source: source.into(),
        }
    }

    #[test]
    fn only_plain_winget_ids_go_to_the_helper() {
        assert!(can_cover(&package("OBSProject.OBSStudio", "winget")));
        assert!(can_cover(&package("Notepad++.Notepad++", "winget")));
        assert!(!can_cover(&package("9NCBCSZSJRSB", "msstore")));
        assert!(!can_cover(&package("Evil;Remove-Item", "winget")));
        assert!(!can_cover(&package(".Hidden", "winget")));
        assert!(!can_cover(&package(&"A".repeat(MAX_ID_LENGTH + 1), "winget")));
    }

    #[test]
    fn a_failure_is_explained_and_a_refusal_keeps_the_helpers_own_words() {
        let failed = read_answer(r#"{"Status":"InstallError","Reboot":false,"Message":"","Code":"0x8A15005F"}"#);
        assert!(!failed.success && failed.message.contains("install folder"));
        let refused = read_answer(r#"{"Status":"Refused","Reboot":false,"Message":"Not in this batch","Code":""}"#);
        assert_eq!(refused.message, "Not in this batch");
    }

    #[test]
    fn an_installer_that_asks_for_a_restart_is_done_and_needs_one() {
        let answer = read_answer(r#"{"Status":"Ok","Reboot":false,"Message":"","Code":"","Exit":3010}"#);
        assert!(answer.success && answer.restart_needed);
    }

    #[test]
    fn the_delete_script_refuses_everything_but_shared_shortcuts() {
        let folder = tempfile::tempdir().unwrap();
        let shared = folder.path().join("Shared").join("Programs");
        let app = shared.join("App");
        fs::create_dir_all(&app).unwrap();
        let elsewhere = folder.path().join("Mine.lnk");
        let (link, document) = (app.join("App's [1].lnk"), shared.join("Notes.txt"));
        for file in [&elsewhere, &link, &document] {
            fs::write(file, "").unwrap();
        }
        let sideways = shared.join(r"..\..\Mine.lnk");
        let script = delete_script(&[elsewhere.clone(), sideways, document.clone(), link]);
        assert!(!script.contains("Mine.lnk"), "paths travel as base64");
        // The real script, with this test's folder in place of Windows' shared ones.
        let (_, rest) = script.split_once(';').unwrap();
        let shared_root = folder.path().join("Shared").display().to_string();
        powershell::run(
            &format!("$roots=@([IO.Path]::GetFullPath($env:SHARED)+'\\');{rest}"),
            &[("SHARED", &shared_root)],
        )
        .unwrap();
        assert!(elsewhere.exists() && document.exists());
        assert!(!app.exists(), "the shortcut and its empty folder are gone");
    }

    /// Runs the real script, without administrator rights and with a made-up update in place of winget's.
    #[test]
    fn the_helper_says_how_an_update_ended() {
        let update = "function Update-WinGetPackage($Id,$MatchOption,$Mode,$Source){\
            [pscustomobject]@{Status='InstallError';RebootRequired=$false;InstallerErrorCode=[uint32]1603;\
            ExtendedErrorCode=[Runtime.InteropServices.COMException]::new('',0x8A150049)}}";
        let allowed = [
            Allowed {
                id: "A.A",
                source: "winget",
            },
            Allowed {
                id: "B.B",
                source: "winget",
            },
        ];
        let name = unique_name();
        let listener = Listener::new(&name).unwrap();
        let script = helper_script(&allowed, &name).replace("Import-Module Microsoft.WinGet.Client", update);
        let helper = thread::spawn(move || powershell::run(&script, &[]));
        let started = Instant::now();
        while !listener.is_connected().unwrap() && started.elapsed() < READY_TIMEOUT {
            thread::sleep(POLL_INTERVAL);
        }
        let mut line = listener.into_line().unwrap();
        assert!(["True", "False"].contains(&line.receive().unwrap().as_str()));
        line.send(r#"["A.A"]"#).unwrap();
        let single = line.receive().unwrap();
        assert!(single.contains(r#""Id":"A.A""#), "{single}");
        assert_eq!(
            read_answer(&single).message,
            "The installer reported an error. (0x8A150049, exit code 1603)"
        );
        line.send(r#"["A.A","B.B"]"#).unwrap();
        let first = line.receive().unwrap();
        let second = line.receive().unwrap();
        assert!(first.contains(r#""Id":"A.A""#), "{first}");
        assert!(second.contains(r#""Id":"B.B""#), "{second}");
        for answer in [&first, &second] {
            assert_eq!(
                read_answer(answer).message,
                "The installer reported an error. (0x8A150049, exit code 1603)"
            );
        }
        line.send(r#"["A.A","Not.Allowed"]"#).unwrap();
        let first = line.receive().unwrap();
        let refused = line.receive().unwrap();
        assert!(first.contains(r#""Id":"A.A""#), "{first}");
        assert!(refused.contains(r#""Id":"Not.Allowed""#), "{refused}");
        assert_eq!(
            read_answer(&first).message,
            "The installer reported an error. (0x8A150049, exit code 1603)"
        );
        assert_eq!(read_answer(&refused).message, "Not in this batch");
        drop(line);
        helper.join().unwrap().expect("it quits when the pipe closes");
    }

    #[test]
    fn the_script_carries_data_only_as_base64() {
        let allowed = [Allowed {
            id: "A.B",
            source: "winget",
        }];
        let script = helper_script(&allowed, r"x';Remove-Item C:\");
        assert!(!script.contains("Remove-Item C:"));
        assert!(!script.contains("A.B"));
    }
}
