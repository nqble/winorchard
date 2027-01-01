//! One PowerShell process with administrator rights for a whole batch: Windows asks once (one UAC prompt) instead of
//! once per installer. Windows only.
//!
//! Safety: the apps it may update are fixed when it starts. They travel inside the script itself as base64 data
//! (never pasted in as code), and Windows shows the prompt for that exact script. WinOrchard then only says which of
//! those apps to do next, through a private pipe (`pipe.rs`); an id outside the list is refused. It can only update,
//! never install, and it quits when WinOrchard closes, because the pipe closes too.
//!
//! Nothing it runs comes from a folder that can be changed without administrator rights: PowerShell itself
//! (`powershell::protected_executable`), the modules PowerShell loads by itself (`OWN_MODULES_ONLY`), and winget's
//! module, which it copies and checks first (`LOAD_MODULE`).
//!
//! `delete_shared_shortcuts` asks separately, and its script only deletes shortcuts in Windows' two shared folders.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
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
use crate::uninstall::entries;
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

/// First in every script that runs as administrator. PowerShell loads a module by itself when one of its commands is
/// first used, from the folders in this list, and the account's own Documents folder is one of them. Only folders that
/// take administrator rights to change stay: PowerShell's own and Windows' two, which installers the helper starts may
/// need. Not `Join-Path`: that would load a module before the list is set. Not `$env:SystemRoot`: the account sets it.
const OWN_MODULES_ONLY: &str = "$env:PSModulePath=$PSHOME+'\\Modules;'+\
    [Environment]::GetFolderPath('ProgramFiles')+'\\WindowsPowerShell\\Modules;'+\
    [Environment]::GetFolderPath('System')+'\\WindowsPowerShell\\v1.0\\Modules';";

/// Loads winget's module for the helper. The bundled module lies in WinOrchard's own folder, which any program of the
/// account can change, so the helper takes a copy into a new folder that only administrators can open, and loads that
/// copy only if every file in it that PowerShell could run was signed by one of `$signers` (those of
/// `resources/winget`; a test checks them; "Microsoft Windows" is what a PC answers when its own Windows lists the same
/// file, as Windows Server does for Newtonsoft's).Nobody else may read the copy either: a link in the bundled folder could
/// have files of the administrator copied into it. A second PowerShell deletes the copy once the helper has ended; it
/// is a new process, so it sets its own module folders. The next helper deletes what a stopped one left.
/// This stops a program without administrator rights when another account answers Windows' prompt. A program of the
/// answering account itself can also make Windows trust a signer of its own, and replace WinOrchard.
/// shortcut: that also takes the copy of a helper another account is running right now, whose update then fails;
/// give each helper a lock on its copy if two accounts ever update as administrator at the same moment.
const LOAD_MODULE: &str = "\
    $signers='Microsoft Corporation','Microsoft 3rd Party Application Component','Json.NET (.NET Foundation)',\
     'Microsoft Windows';\
    if(-not $modules){Import-Module Microsoft.WinGet.Client}else{\
     $root=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'WinOrchard helper';\
     Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue;\
     $copy=(New-Item -ItemType Directory -Path (Join-Path $root ([guid]::NewGuid()))).FullName;\
     $acl=Get-Acl -LiteralPath $copy;$acl.SetSecurityDescriptorSddlForm('D:PAI(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)','Access');\
     Set-Acl -LiteralPath $copy -AclObject $acl;$env:WINORCHARD_COPY=$copy;\
     Start-Process -WindowStyle Hidden -FilePath (Get-Process -Id $PID).Path -ArgumentList \"-NoProfile -NonInteractive \
      -Command `$env:PSModulePath=`$PSHOME+'\\Modules';Wait-Process -Id $PID -ErrorAction SilentlyContinue;\
      Remove-Item -LiteralPath `$env:WINORCHARD_COPY -Recurse -Force;\
      [IO.Directory]::Delete((Split-Path `$env:WINORCHARD_COPY))\";\
     Copy-Item -LiteralPath (Join-Path $modules 'Microsoft.WinGet.Client') -Destination $copy -Recurse;\
     foreach($f in Get-ChildItem -LiteralPath $copy -Recurse -Force){\
      if($f.Attributes -band [IO.FileAttributes]::ReparsePoint){throw \"winget's module has a link: $($f.Name)\"};\
      if($f.PSIsContainer -or $f.Extension -in '.txt','.xml'){continue};\
      $s=Get-AuthenticodeSignature -LiteralPath $f.FullName;\
      $by=if($s.SignerCertificate){$s.SignerCertificate.GetNameInfo('SimpleName',$false)};\
      if($s.Status -ne 'Valid' -or $by -cnotin $signers){\
       throw \"winget's module has a file of unknown origin: $($f.Name), signed by '$by' ($($s.StatusMessage))\"}};\
     Import-Module (Join-Path $copy 'Microsoft.WinGet.Client')};";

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
    for_everyone: bool,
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
        let installed = entries::all();
        let allowed: Vec<Allowed> = packages
            .iter()
            .filter(|p| can_cover(p))
            .map(|p| Allowed {
                id: &p.id,
                source: &p.source,
                for_everyone: winget::is_msi_for_everyone(&installed, p),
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
        let process = match run_as_administrator(&helper_script(&allowed, &name, powershell::bundled_modules())) {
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

    /// Asks the helper to update one app and waits for the result. Blocks: call it from a worker thread.
    pub fn update(&mut self, id: &str) -> Outcome {
        let started = Instant::now();
        let Ok(answer) = self.line.send(id).and_then(|_| self.line.receive()) else {
            return failure("The administrator helper stopped unexpectedly.".into());
        };
        let outcome = read_answer(&answer);
        let seconds = started.elapsed().as_secs_f64();
        debug::log(&format!(
            "[admin] update {id}: {} in {seconds:.1} s",
            describe(&outcome)
        ));
        if !outcome.success {
            debug::problem(&format!("[admin] update {id}: {}", outcome.message));
        }
        outcome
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
        Ok((answer, line)) if ["True", "False"].contains(&answer.as_str()) => (answer, line),
        Ok((why_not, _)) => return Start::Failed(why_not),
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
    let Ok(raw) = serde_json::from_str::<RawResult>(text) else {
        return failure("The administrator helper gave an answer WinOrchard couldn't read.".into());
    };
    if raw.status == "Refused" {
        return failure(raw.message.unwrap_or_default());
    }
    winget::outcome(&raw.status, raw.reboot, raw.code, raw.exit, raw.message.as_deref())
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

/// Moves shortcuts from the desktop and Start menu that all accounts share to the Recycle Bin, after one UAC prompt. If the user says No,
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
/// shared desktop or Start menu goes to the bin of the account that said yes, then its folder is deleted if it is empty.
fn delete_script(files: &[PathBuf]) -> String {
    let list: Vec<_> = files.iter().map(|file| file.to_string_lossy()).collect();
    format!(
        "$roots=@('CommonDesktopDirectory','CommonStartMenu' | ForEach-Object {{[Environment]::GetFolderPath($_)+'\\'}});\
         Add-Type -AssemblyName Microsoft.VisualBasic;\
         $files=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')) -split \"`n\";\
         foreach($file in $files){{\
          $path=[IO.Path]::GetFullPath($file);\
          $shared=$roots | Where-Object {{$path.StartsWith($_,'OrdinalIgnoreCase')}};\
          if(-not $shared -or [IO.Path]::GetExtension($path) -notin '.lnk','.url'){{continue}};\
          try{{[Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($path,'OnlyErrorDialogs','SendToRecycleBin')}}catch{{}};\
          $folder=Split-Path $path;\
          if((Split-Path $folder -Leaf) -notin 'Programs','Start Menu','Desktop' -and -not (Get-ChildItem -LiteralPath $folder -Force)){{\
           Remove-Item -LiteralPath $folder -EA SilentlyContinue}}\
         }}",
        BASE64.encode(list.join("\n"))
    )
}

/// The helper's script. Data (the allow-list, the pipe's name, the bundled modules folder) goes in as base64 and is
/// decoded inside the script, so nothing in an app's id can change what the script does. Without bundled modules (a
/// bare `cargo run`) winget's module has to be one of PowerShell's own. It first says whether it has
/// administrator rights, then answers each id with one line. If winget's module didn't load, it says why instead and
/// stays until WinOrchard has read that. `Anonymous`: WinOrchard's end of the pipe can't borrow the helper's rights.
/// `$allowed` without `@( )`: in Windows' own PowerShell that would make the whole list one app.
fn helper_script(allowed: &[Allowed], pipe: &str, modules: Option<&Path>) -> String {
    let encode = |text: &str| BASE64.encode(text.as_bytes());
    let allowed_json = serde_json::to_string(allowed).unwrap_or_default();
    let modules = modules.map(|path| encode(&path.to_string_lossy())).unwrap_or_default();
    format!(
        "$ErrorActionPreference='Stop';function D($s){{[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($s))}};\
         $modules=D '{modules}';$failed=$null;try{{{LOAD_MODULE}}}catch{{$failed=\"$_\" -replace '\\s+',' '}};{update_app}\
         $allowed=ConvertFrom-Json (D '{allowed}');\
         $pipe=[IO.Pipes.NamedPipeClientStream]::new('.',(D '{pipe}'),[IO.Pipes.PipeDirection]::InOut,\
          [IO.Pipes.PipeOptions]::None,[Security.Principal.TokenImpersonationLevel]::Anonymous);\
         $pipe.Connect({CONNECT_TIMEOUT_MS});$utf8=[Text.UTF8Encoding]::new($false);\
         $in=[IO.StreamReader]::new($pipe,$utf8);$answer=[IO.StreamWriter]::new($pipe,$utf8);\
         $answer.AutoFlush=$true;$answer.NewLine=\"`n\";\
         if($null -ne $failed){{$answer.WriteLine($failed);$null=$in.ReadLine();exit 1}};\
         $answer.WriteLine(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator));\
         while($null -ne ($id=$in.ReadLine())){{\
          $out=[ordered]@{{Status='Refused';Reboot=$false;Message='Not in this batch';Code='';Exit=0}};\
          $a=$allowed | Where-Object {{$_.Id -ceq $id}} | Select-Object -First 1;\
          if($a){{try{{$h=@{{Id=$a.Id;MatchOption='Equals';Mode='Silent'}};if($a.Source){{$h.Source=$a.Source}};\
           $r=Update-App $h $a.ForEveryone;$out.Status=[string]$r.Status;$out.Reboot=[bool]$r.RebootRequired;\
           $out.Exit=[uint32]$r.InstallerErrorCode;$out.Message=[string]$r.ExtendedErrorCode.Message;\
           if($r.ExtendedErrorCode){{$out.Code='0x{{0:X8}}' -f $r.ExtendedErrorCode.HResult}}\
          }}catch{{$out.Status='Error';$out.Message=$_.Exception.Message}}}};\
          $answer.WriteLine(($out|ConvertTo-Json -Compress))\
         }}",
        update_app = winget::UPDATE_APP,
        allowed = encode(&allowed_json),
        pipe = encode(pipe),
        modules = modules,
    )
}

/// Starts PowerShell with "Run as administrator", which shows the UAC prompt.
fn run_as_administrator(script: &str) -> Result<ProcessHandle, Start> {
    let file = wide(powershell::protected_executable().as_os_str());
    let verb = wide(OsStr::new("runas"));
    let parameters = wide(OsStr::new(&administrator_parameters(script)));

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

/// Windows' default Restricted policy stops Import-Module at the bundled module's Format.ps1xml.
/// -EncodedCommand takes the script as base64 of UTF-16LE.
fn administrator_parameters(script: &str) -> String {
    let script = format!("{OWN_MODULES_ONLY}{script}");
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!(
        "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -WindowStyle Hidden -EncodedCommand {}",
        BASE64.encode(utf16)
    )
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
    use std::os::windows::io::IntoRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    use super::*;
    use crate::leftovers::recycle_bin;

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

    /// Uses the real Recycle Bin, and takes the shortcut out again.
    #[test]
    fn the_delete_script_refuses_everything_but_shared_shortcuts() {
        let folder = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        let root = PathBuf::from(root.to_str().unwrap().trim_start_matches(r"\\?\"));
        let shared = root.join("Shared").join("Programs");
        let app = shared.join("App");
        fs::create_dir_all(&app).unwrap();
        let elsewhere = root.join("Mine.lnk");
        let (link, document) = (app.join("App's [1].lnk"), shared.join("Notes.txt"));
        for file in [&elsewhere, &link, &document] {
            fs::write(file, "").unwrap();
        }
        let sideways = shared.join(r"..\..\Mine.lnk");
        let script = delete_script(&[elsewhere.clone(), sideways, document.clone(), link.clone()]);
        assert!(!script.contains("Mine.lnk"), "paths travel as base64");
        // The real script, with this test's folder in place of Windows' shared ones.
        let (_, rest) = script.split_once(';').unwrap();
        let shared_root = root.join("Shared").display().to_string();
        powershell::run(
            &format!("{OWN_MODULES_ONLY}$roots=@([IO.Path]::GetFullPath($env:SHARED)+'\\');{rest}"),
            &[("SHARED", &shared_root)],
        )
        .unwrap();
        assert!(elsewhere.exists() && document.exists());
        assert!(!app.exists(), "the shortcut and its empty folder are gone");
        let in_bin = recycle_bin::find(&link).expect("it is in the bin");
        recycle_bin::take_out(&in_bin, &link).unwrap();
        assert!(link.is_file());
    }

    /// Runs the real script, without administrator rights and with a made-up update in place of winget's.
    #[test]
    fn the_helper_says_how_an_update_ended() {
        let update = "function Update-WinGetPackage($Id,$MatchOption,$Mode,$Source){\
            [pscustomobject]@{Status='InstallError';RebootRequired=$false;InstallerErrorCode=[uint32]1603;\
            ExtendedErrorCode=[Runtime.InteropServices.COMException]::new('',0x8A150049)}}";
        let allowed = [Allowed {
            id: "A.A",
            source: "winget",
            for_everyone: false,
        }];
        let name = unique_name();
        let listener = Listener::new(&name).unwrap();
        let script = helper_script(&allowed, &name, None).replace("Import-Module Microsoft.WinGet.Client", update);
        let helper = thread::spawn(move || powershell::run(&script, &[]));
        let mut line = greeted(listener);
        line.send("A.A").unwrap();
        assert_eq!(
            read_answer(&line.receive().unwrap()).message,
            "The installer reported an error. (0x8A150049, exit code 1603)"
        );
        line.send("Not.Allowed").unwrap();
        assert_eq!(read_answer(&line.receive().unwrap()).message, "Not in this batch");
        drop(line);
        helper.join().unwrap().expect("it quits when the pipe closes");
    }

    /// The other end once the helper has said whether it is an administrator.
    fn greeted(listener: Listener) -> Line {
        let started = Instant::now();
        while !listener.is_connected().unwrap() && started.elapsed() < READY_TIMEOUT {
            thread::sleep(POLL_INTERVAL);
        }
        let mut line = listener.into_line().unwrap();
        assert!(["True", "False"].contains(&line.receive().unwrap().as_str()));
        line
    }

    /// Windows' own PowerShell, used when there is no PowerShell 7, hands on a list from JSON as one thing.
    #[test]
    fn each_of_several_apps_is_updated_by_its_own_id_in_both_powershells() {
        let update = "function Get-WinGetPackage($Id,$MatchOption){[pscustomobject]@{AvailableVersions=@('2.0','1.0')}};\
            function Update-WinGetPackage([string]$Id,$MatchOption,$Mode,$Source,$Version,$InstallerType,$Custom){\
            [pscustomobject]@{Status=\"$Id $Custom\";RebootRequired=$false;InstallerErrorCode=[uint32]0;ExtendedErrorCode=$null}}";
        let allowed = ["A.A", "B.B"].map(|id| Allowed {
            id,
            source: "winget",
            for_everyone: id == "B.B",
        });
        for program in [powershell::executable(), PathBuf::from("powershell.exe")] {
            let name = unique_name();
            let listener = Listener::new(&name).unwrap();
            let script = helper_script(&allowed, &name, None).replace("Import-Module Microsoft.WinGet.Client", update);
            let mut helper = Command::new(&program)
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .unwrap();
            let mut line = greeted(listener);
            for (id, ran) in [("B.B", "B.B ALLUSERS=1"), ("A.A", "A.A ")] {
                line.send(id).unwrap();
                let answer: RawResult = serde_json::from_str(&line.receive().unwrap()).unwrap();
                assert_eq!(answer.status, ran, "{}", program.display());
            }
            line.send("Not.Allowed").unwrap();
            assert_eq!(read_answer(&line.receive().unwrap()).message, "Not in this batch");
            drop(line);
            assert!(helper.wait().unwrap().success());
        }
    }

    #[test]
    fn the_administrator_helper_allows_the_bundled_module_and_searches_protected_folders_only() {
        let script = format!("{OWN_MODULES_ONLY}Write-Output 'hi'");
        let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(
            administrator_parameters("Write-Output 'hi'"),
            format!(
                "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -WindowStyle Hidden -EncodedCommand {}",
                BASE64.encode(utf16)
            )
        );
    }

    #[test]
    fn the_script_carries_data_only_as_base64() {
        let allowed = [Allowed {
            id: "A.B",
            source: "winget",
            for_everyone: false,
        }];
        let script = helper_script(&allowed, r"x';Remove-Item C:\", None);
        assert!(!script.contains("Remove-Item C:"));
        assert!(!script.contains("A.B"));
    }

    #[test]
    fn the_script_loads_the_bundled_module_from_its_checked_copy_only() {
        let allowed = [Allowed {
            id: "A.B",
            source: "winget",
            for_everyone: false,
        }];
        let modules = Path::new(r"C:\Users\Me\AppData\Local\WinOrchard\winget");
        let script = helper_script(&allowed, "pipe", Some(modules));
        assert!(!script.contains(r"WinOrchard\winget"));
        assert!(script.contains(&BASE64.encode(modules.to_string_lossy().as_bytes())));
        assert!(script.contains("Import-Module (Join-Path $copy 'Microsoft.WinGet.Client')"));
        assert!(
            !script.contains("PSModulePath=$modules"),
            "the bundled folder is never searched"
        );
    }

    /// `script` with the folder `TEST_ROOT` in place of Program Files (no administrator rights here) and everyone let into
    /// the copy, so a test can look at it.
    fn in_test_folder(script: &str) -> String {
        let script = script
            .replace("[Environment]::GetFolderPath('ProgramFiles')", "$env:TEST_ROOT")
            .replace("(A;OICI;FA;;;SY)", "(A;OICI;FA;;;SY)(A;OICI;FA;;;WD)");
        assert!(script.contains("$env:TEST_ROOT") && script.contains(";;;WD)"));
        script
    }

    /// The module-loading part of the helper in `program`. Prints the module's folder.
    fn load_module(program: &Path, modules: &Path, root: &Path, load: &str) -> std::process::Output {
        let load = in_test_folder(load);
        let script = format!(
            "{OWN_MODULES_ONLY}$ErrorActionPreference='Stop';$modules=$env:TEST_MODULES;{load}\
             (Get-Command Update-WinGetPackage).Module.ModuleBase"
        );
        Command::new(program)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "RemoteSigned",
                "-Command",
                &script,
            ])
            .env("TEST_ROOT", root)
            .env("TEST_MODULES", modules)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap()
    }

    /// The second PowerShell deletes the copy a moment after the first has ended.
    fn is_cleaned_up(root: &Path) -> bool {
        let started = Instant::now();
        while root.join("WinOrchard helper").exists() && started.elapsed() < READY_TIMEOUT {
            thread::sleep(POLL_INTERVAL);
        }
        !root.join("WinOrchard helper").exists()
    }

    /// Fails when a new version of the bundled module has a signer `LOAD_MODULE` doesn't name.
    #[test]
    fn the_bundled_module_is_loaded_from_a_copy_in_both_powershells() {
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"resources\winget");
        for program in [powershell::executable(), PathBuf::from("powershell.exe")] {
            let root = tempfile::tempdir().unwrap();
            let loaded = load_module(&program, &bundled, root.path(), LOAD_MODULE);
            let (printed, errors) = (
                String::from_utf8_lossy(&loaded.stdout),
                String::from_utf8_lossy(&loaded.stderr),
            );
            assert!(loaded.status.success(), "{}: {errors}", program.display());
            assert!(
                printed.contains("WinOrchard helper"),
                "{}: {printed}",
                program.display()
            );
            assert!(!printed.contains("resources"), "{}: {printed}", program.display());
            assert!(is_cleaned_up(root.path()), "{}", program.display());
        }
    }

    /// A valid signature is not enough: anyone can buy one.
    #[test]
    fn a_module_signed_by_somebody_else_is_refused() {
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"resources\winget");
        let without_microsoft = LOAD_MODULE.replace("'Microsoft Corporation',", "");
        assert_ne!(without_microsoft, LOAD_MODULE);
        let root = tempfile::tempdir().unwrap();
        let loaded = load_module(Path::new("powershell.exe"), &bundled, root.path(), &without_microsoft);
        let errors = String::from_utf8_lossy(&loaded.stderr);
        assert!(
            !loaded.status.success() && errors.contains("unknown origin"),
            "{errors}"
        );
        assert!(is_cleaned_up(root.path()));
    }

    /// PowerShell 7 makes its list of module folders anew when it starts, with the account's own folder first.
    #[test]
    fn the_powershell_that_deletes_the_copy_searches_its_own_folder_only() {
        assert!(LOAD_MODULE.contains("-Command `$env:PSModulePath=`$PSHOME+'\\Modules';Wait-Process"));
    }

    /// The bundled folder is the account's own: another program could have put its own module there.
    #[test]
    fn a_module_nobody_signed_is_refused_before_it_runs() {
        let (made_up, root) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let module = made_up.path().join("Microsoft.WinGet.Client");
        let ran = made_up.path().join("ran.txt");
        fs::create_dir(&module).unwrap();
        let code = format!(
            "Set-Content -LiteralPath '{}' 1;function Update-WinGetPackage{{}}",
            ran.display()
        );
        fs::write(module.join("Microsoft.WinGet.Client.psm1"), code).unwrap();
        for program in [powershell::executable(), PathBuf::from("powershell.exe")] {
            let loaded = load_module(&program, made_up.path(), root.path(), LOAD_MODULE);
            let errors = String::from_utf8_lossy(&loaded.stderr);
            assert!(!loaded.status.success(), "{}", program.display());
            assert!(errors.contains("unknown origin"), "{}: {errors}", program.display());
            assert!(!ran.exists(), "{}", program.display());
            assert!(is_cleaned_up(root.path()), "{}", program.display());
        }
    }

    /// Otherwise the log only says that the helper didn't start: nobody sees the error in its hidden window.
    #[test]
    fn a_refused_module_is_named_in_both_powershells() {
        let made_up = tempfile::tempdir().unwrap();
        let module = made_up.path().join("Microsoft.WinGet.Client");
        fs::create_dir(&module).unwrap();
        fs::write(module.join("Microsoft.WinGet.Client.psm1"), "").unwrap();
        for program in [powershell::executable(), PathBuf::from("powershell.exe")] {
            let root = tempfile::tempdir().unwrap();
            let name = unique_name();
            let listener = Listener::new(&name).unwrap();
            let script = in_test_folder(&helper_script(&[], &name, Some(made_up.path())));
            let script = format!("{OWN_MODULES_ONLY}{script}");
            let helper = Command::new(&program)
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .env("TEST_ROOT", root.path())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .unwrap();
            let process = ProcessHandle(helper.into_raw_handle());
            let Start::Failed(reason) = wait_until_ready(listener, process, HashSet::new()) else {
                panic!("{} took the module", program.display());
            };
            let named = reason.contains("unknown origin: Microsoft.WinGet.Client.psm1");
            assert!(named, "{}: {reason}", program.display());
            assert!(is_cleaned_up(root.path()), "{}", program.display());
        }
    }
}
