//! Runs a PowerShell script without a console window and returns what it printed.
//! winget is reached through its PowerShell module (see winget/), which returns structured objects.
//! The copy of that module shipped in `resources/winget/` is passed to the scripts as `WINORCHARD_PSMODULES`, so
//! they load it without the user installing `Microsoft.WinGet.Client` by hand.
//! Values a person typed are passed as environment variables, never pasted into the script text.

#[cfg(windows)]
use std::path::Component;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows: start the process without opening a console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The resource folder holding the PowerShell modules shipped with WinOrchard (see `bundle.resources`).
static BUNDLED_MODULE_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Remembers the bundled modules folder found in the app's resource directory. Does nothing when the folder is
/// missing (tests and bare `cargo run` builds have no bundled resources).
pub fn use_bundled_modules(root: PathBuf) {
    let root = plain_path(root);
    if root.join("Microsoft.WinGet.Client").is_dir() {
        let _ = BUNDLED_MODULE_ROOT.set(root);
    }
}

/// The bundled modules folder, when the app found one at startup.
pub fn bundled_modules() -> Option<&'static Path> {
    BUNDLED_MODULE_ROOT.get().map(|root| root.as_path())
}

/// Strips Windows' `\\?\` prefix from a canonical path. PowerShell 7 skips such an entry on `PSModulePath` and
/// Windows PowerShell 5.1 fails to load the module from it; Tauri's `resource_dir()` returns paths in that form.
fn plain_path(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

/// PowerShell 7 (`pwsh.exe`) when it's installed, Windows PowerShell otherwise.
pub fn executable() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("pwsh.exe"))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| PathBuf::from("powershell.exe"))
}

/// The PowerShell to start with administrator rights: only one in a folder that takes those rights to change. The PATH
/// can name others. PowerShell 7 as `executable` finds it if it qualifies, Windows' own otherwise.
#[cfg(windows)]
pub fn protected_executable() -> PathBuf {
    let programs = machine_folder(r"SOFTWARE\Microsoft\Windows\CurrentVersion", "ProgramFilesDir");
    // The Microsoft Store's PowerShell is a stand-in on the PATH; only PowerShell itself knows where it really is.
    let newest = run("[Diagnostics.Process]::GetCurrentProcess().MainModule.FileName", &[])
        .map(|path| PathBuf::from(path.trim()))
        .ok()
        .filter(|path| programs.is_some_and(|programs| is_inside(path, &programs)));
    newest.unwrap_or_else(|| {
        machine_folder(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "SystemRoot")
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    })
}

/// Read from the part of the registry only administrators can change; environment variables are the user's.
#[cfg(windows)]
fn machine_folder(key: &str, value: &str) -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(key)
        .ok()?;
    key.get_value::<String, _>(value).ok().map(PathBuf::from)
}

#[cfg(windows)]
fn is_inside(path: &Path, folder: &Path) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let goes_up = path.components().any(|part| part == Component::ParentDir);
    !goes_up && path.is_file() && lower(path).starts_with(lower(folder))
}

/// Runs `script` and returns its standard output. A non-zero exit becomes an error carrying PowerShell's message.
pub fn run(script: &str, env: &[(&str, &str)]) -> Result<String, String> {
    let mut command = Command::new(executable());
    command.args(arguments(script));
    // PowerShell 7 colors its errors even when no terminal shows them.
    command.env("NO_COLOR", "1");
    for (key, value) in env {
        command.env(key, value);
    }
    if let Some(root) = bundled_modules() {
        command.env("WINORCHARD_PSMODULES", root);
    }
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    let output = command
        .output()
        .map_err(|e| format!("Could not start PowerShell: {e}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if message.is_empty() {
        return Err(format!("PowerShell exited with {}", output.status));
    }
    Err(message)
}

/// Windows' default Restricted policy stops `Import-Module` at the bundled module's Format.ps1xml.
fn arguments(script: &str) -> [&str; 6] {
    [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "RemoteSigned",
        "-Command",
        script,
    ]
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn administrator_rights_only_go_to_a_powershell_in_a_protected_folder() {
        let chosen = protected_executable();
        assert!(chosen.is_absolute() && chosen.is_file(), "{chosen:?}");
        let windows = machine_folder(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "SystemRoot").unwrap();
        let programs = machine_folder(r"SOFTWARE\Microsoft\Windows\CurrentVersion", "ProgramFilesDir").unwrap();
        assert!(
            is_inside(&chosen, &windows) || is_inside(&chosen, &programs),
            "{chosen:?}"
        );
    }

    #[test]
    fn a_program_elsewhere_is_not_inside_a_protected_folder() {
        let folder = tempfile::tempdir().unwrap();
        let (inside, beside) = (folder.path().join("Programs"), folder.path().join("Programs2"));
        for place in [&inside, &beside] {
            std::fs::create_dir(place).unwrap();
            std::fs::write(place.join("pwsh.exe"), "").unwrap();
        }
        assert!(is_inside(&folder.path().join(r"PROGRAMS\pwsh.exe"), &inside));
        assert!(!is_inside(&beside.join("pwsh.exe"), &inside));
        assert!(!is_inside(&inside.join(r"..\Programs2\pwsh.exe"), &inside));
        assert!(!is_inside(&inside.join("missing.exe"), &inside));
    }

    #[test]
    fn scripts_run_with_remote_signed_policy() {
        assert_eq!(
            arguments("Get-Date"),
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "RemoteSigned",
                "-Command",
                "Get-Date"
            ]
        );
    }

    /// The window shows this text. A shell that sets NO_COLOR itself hides the fault.
    #[test]
    fn an_error_is_plain_text() {
        let error = run("$ErrorActionPreference='Stop';Import-Module Does.Not.Exist", &[]).unwrap_err();
        assert!(error.contains("Does.Not.Exist"));
        assert!(!error.contains('\u{1b}'), "{error:?}");
    }

    #[test]
    fn a_verbatim_resource_path_is_made_plain_before_use() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("winget");
        std::fs::create_dir_all(root.join("some-other-module")).unwrap();
        use_bundled_modules(root.clone());
        assert_eq!(bundled_modules(), None);
        std::fs::create_dir_all(root.join("Microsoft.WinGet.Client")).unwrap();
        let verbatim = std::fs::canonicalize(&root).unwrap();
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"), "{verbatim:?}");
        use_bundled_modules(verbatim);
        let stored = bundled_modules().unwrap();
        assert_eq!(stored, plain_path(std::fs::canonicalize(&root).unwrap()));
        assert!(!stored.to_string_lossy().starts_with(r"\\?\"));
    }
}
