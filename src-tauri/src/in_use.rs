//! Which open programs use an app's files: most often the reason its installer failed, though winget only passes on
//! the installer's own number. Windows only. The queue asks after a failure (`queue/mod.rs`), never before.
//! Of a program running as administrator only its own path can be read, not the other files it uses.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W, Process32FirstW,
    Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use crate::per_user;
use crate::uninstall::entries;

/// `C:\`, `Program Files`, the app: anything shorter holds other apps too.
const MIN_FOLDER_PARTS: usize = 4;

/// The programs that have files open from the folders of the app Windows lists under `name`, like "Discord".
pub fn programs_using(name: &str) -> Vec<String> {
    let folders = install_folders(name);
    if folders.is_empty() {
        return Vec::new();
    }
    programs_with_files_in(&folders)
}

pub fn programs_with_files_in(folders: &[PathBuf]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for process in running_processes() {
        let mut files = loaded_files(process);
        if files.is_empty() {
            files.extend(program_path(process));
        }
        let uses_app = files
            .iter()
            .any(|file| folders.iter().any(|folder| is_in(file, folder)));
        // A process's first file is its own program. Windows' own parts can't be closed by hand.
        let program = files.first().filter(|program| uses_app && !is_part_of_windows(program));
        names.extend(program.and_then(|p| Some(p.file_stem()?.to_string_lossy().into_owned())));
    }
    names.into_iter().collect()
}

/// Whether the file or folder is the folder, or lies in it.
pub fn is_in(file: &Path, folder: &Path) -> bool {
    lower(file).starts_with(lower(folder))
}

fn is_part_of_windows(program: &Path) -> bool {
    std::env::var_os("SystemRoot").is_some_and(|windows| is_in(program, Path::new(&windows)))
}

fn lower(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// From Windows' uninstall entries. Few name the folder itself, but most name a file in it.
fn install_folders(name: &str) -> Vec<PathBuf> {
    let entries = entries::all().into_iter();
    entries
        .filter(|entry| per_user::is_same_app(&entry.name, name))
        .flat_map(|entry| folders_named_by(&entry.folder, &[&entry.uninstall, &entry.icon]))
        .collect()
}

/// Only folders that belong to a single app.
pub fn folders_named_by(place: &str, files: &[&str]) -> Vec<PathBuf> {
    let folder_of = |text: &&str| program_in(text)?.parent().map(Path::to_path_buf);
    let place = Some(PathBuf::from(place.trim().trim_matches('"')));
    let named = std::iter::once(place).chain(files.iter().map(folder_of));
    named
        .flatten()
        .map(with_long_names)
        .filter(|folder| belongs_to_one_app(folder))
        .collect()
}

/// `C:\PROGRA~1\App` → `C:\Program Files\App`: written the short way, a folder isn't recognized. Its end may be gone.
pub fn with_long_names(path: PathBuf) -> PathBuf {
    if !path.to_string_lossy().contains('~') {
        return path;
    }
    let long = path.ancestors().find_map(|folder| {
        let known = folder.canonicalize().ok()?;
        let known = PathBuf::from(known.to_str()?.strip_prefix(r"\\?\")?);
        let rest = path.strip_prefix(folder).ok()?;
        known.is_absolute().then(|| known.join(rest))
    });
    long.unwrap_or(path)
}

/// The program in a command line like `"C:\App\Uninstall App.exe" /user` or an icon like `C:\App\app.exe,0`.
pub fn program_in(text: &str) -> Option<PathBuf> {
    let end = text.to_ascii_lowercase().find(".exe")? + ".exe".len();
    Some(PathBuf::from(text.get(..end)?.trim_start_matches(['"', ' '])))
}

/// Only when Windows' answer is a clear no: a program on a drive that is asleep or locked isn't gone.
pub fn is_gone(program: &Path) -> bool {
    let has_drive = || program.ancestors().last().is_some_and(Path::exists);
    program.is_absolute() && matches!(program.try_exists(), Ok(false)) && has_drive()
}

fn belongs_to_one_app(folder: &Path) -> bool {
    let parts: Vec<Component> = folder.components().collect();
    let shared = parts.contains(&Component::ParentDir) || is_part_of_windows(folder);
    folder.is_absolute() && parts.len() >= MIN_FOLDER_PARTS && !shared
}

/// A list Windows made of what is running or loaded right now.
struct Snapshot(HANDLE);

impl Snapshot {
    fn take(what: u32, process: u32) -> Option<Self> {
        // SAFETY: takes plain numbers and returns a handle this struct then owns.
        let handle = unsafe { CreateToolhelp32Snapshot(what, process) };
        (handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        // SAFETY: this is the only owner of the handle.
        unsafe { CloseHandle(self.0) };
    }
}

fn running_processes() -> Vec<u32> {
    let mut found = Vec::new();
    let Some(list) = Snapshot::take(TH32CS_SNAPPROCESS, 0) else {
        return found;
    };
    // SAFETY: the entry is plain data, and Windows wants its size filled in before the first call.
    unsafe {
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list.0, &mut entry);
        while more != 0 {
            found.push(entry.th32ProcessID);
            more = Process32NextW(list.0, &mut entry);
        }
    }
    // Process 0 is Windows idling; asked about it, Windows answers for WinOrchard itself.
    found.retain(|id| *id != 0 && *id != std::process::id());
    found
}

/// Windows tells this much about programs running as administrator too.
fn program_path(process: u32) -> Option<PathBuf> {
    const LONGEST_PATH: usize = 32_768;
    let mut path = vec![0u16; LONGEST_PATH];
    let mut length = LONGEST_PATH as u32;
    // SAFETY: Windows writes at most `length` units into `path`, and the handle is closed before it goes out of use.
    let found = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        found != 0
    };
    found.then(|| PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
}

/// The program itself comes first, then its libraries. Empty for a program running as administrator.
fn loaded_files(process: u32) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(list) = Snapshot::take(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, process) else {
        return found;
    };
    // SAFETY: as in `running_processes`.
    unsafe {
        let mut entry: MODULEENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
        let mut more = Module32FirstW(list.0, &mut entry);
        while more != 0 {
            let length = entry.szExePath.iter().position(|unit| *unit == 0);
            let path = &entry.szExePath[..length.unwrap_or(entry.szExePath.len())];
            found.push(PathBuf::from(String::from_utf16_lossy(path)));
            more = Module32NextW(list.0, &mut entry);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    #[test]
    fn a_program_with_a_file_from_the_folder_is_named_until_it_closes() {
        let folder = tempfile::tempdir().unwrap();
        let folders = [folder.path().canonicalize().unwrap()].map(|path| {
            // Windows reports loaded files without this prefix.
            PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\"))
        });
        let program = folders[0].join("Camera User.exe");
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
        assert!(programs_with_files_in(&folders).is_empty());

        let mut running = Command::new(&program)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let found = programs_with_files_in(&folders);
        running.kill().unwrap();
        running.wait().unwrap();
        assert_eq!(found, ["Camera User"]);
    }

    /// Needs no administrator: the way that works for those programs has to name an ordinary one as well.
    #[test]
    fn a_program_is_found_by_its_own_path_alone() {
        let own = program_path(std::process::id()).unwrap();
        assert_eq!(lower(&own), lower(&std::env::current_exe().unwrap()));
        assert_eq!(program_path(0), None);
    }

    #[test]
    fn the_folder_comes_from_whatever_the_uninstall_entry_names() {
        let files = [
            r#""C:\Program Files\App One\Uninstall App.exe" /currentuser"#,
            r"C:\Program Files\App One\bin\app.exe,0",
        ];
        let folders = folders_named_by(r#""D:\Games\Apps\One\""#, &files);
        let expected = [
            r"D:\Games\Apps\One\",
            r"C:\Program Files\App One",
            r"C:\Program Files\App One\bin",
        ];
        assert_eq!(folders, expected.map(PathBuf::from));
    }

    /// Otherwise an app's own folder isn't recognized, and is offered for removal.
    #[test]
    fn a_folder_with_a_short_name_is_known_by_its_long_one() {
        if !Path::new(r"C:\PROGRA~1").is_dir() {
            return; // Short names can be turned off for a drive.
        }
        let files = [r"C:\PROGRA~1\No such app~1\uninstall.exe /S"];
        let expected = [r"C:\Program Files\No such app~1"].map(PathBuf::from);
        assert_eq!(folders_named_by("", &files), expected, "the end of it may be gone");
        assert!(folders_named_by(r"C:\PROGRA~1", &[r"C:\PROGRA~1\uninstall.exe"]).is_empty());
    }

    #[test]
    fn folders_that_hold_other_apps_too_are_left_out() {
        let files = [
            "MsiExec.exe /X{1234}",
            r"C:\Windows\System32\setup\uninstall.exe",
            r"C:\Program Files\uninstall.exe",
        ];
        assert!(folders_named_by("", &files).is_empty());
        assert!(folders_named_by(r"C:\Program Files", &[]).is_empty());
        assert!(folders_named_by(r"C:\", &[]).is_empty());
    }
}
