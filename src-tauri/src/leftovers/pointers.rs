//! What opens a program without being one: shortcuts, startup entries, App Paths and scheduled tasks of this account.
//! When the program goes and one of these stays, it opens nothing any more. `pointers.ps1` does the reading.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use super::folders::{self, known_folder};
use super::{Kind, Leftover, Reason};
use crate::in_use::program_in;
use crate::{debug, powershell};

const SCRIPT: &str = include_str!("pointers.ps1");
const STARTUP: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    pub kind: Kind,
    /// A shortcut's file, a task's path, or the name of a startup entry or App Path.
    pub place: String,
    /// The command it runs.
    pub opens: String,
}

/// Empty when they can't be read: then none is shown as left behind.
pub fn read_all() -> Vec<Pointer> {
    let read = debug::timed("Shortcuts, startup entries and tasks", read, |found| {
        format!("{} found", found.len())
    });
    read.unwrap_or_default()
}

fn read() -> Result<Vec<Pointer>, String> {
    let json = powershell::run(SCRIPT, &[])?;
    serde_json::from_str(json.trim()).map_err(|error| error.to_string())
}

impl Pointer {
    fn program(&self) -> Option<PathBuf> {
        program_in(&self.opens).filter(|program| program.is_absolute())
    }

    pub fn works(&self) -> bool {
        self.program().is_some_and(|program| program.is_file())
    }

    /// `None` while its program is there, or when removing it takes administrator rights.
    pub fn as_leftover(&self) -> Option<Leftover> {
        let program = self.program()?;
        let is_own = match self.kind {
            Kind::Shortcut => is_own_file(Path::new(&self.place)),
            Kind::Task => is_own_file(&task_file(&self.place)?),
            _ => true,
        };
        // Windows' answer has to be a clear no: a drive that is asleep or locked isn't a program that is gone.
        let is_gone = matches!(program.try_exists(), Ok(false)) && has_drive(&program);
        (is_own && is_gone).then(|| Leftover {
            program: Some(program.to_string_lossy().into_owned()),
            ..Leftover::new(self.kind, self.full_place(), Reason::OpensNothing)
        })
    }

    pub fn opens_from(&self, folders: &[PathBuf]) -> bool {
        self.program()
            .is_some_and(|program| folders.iter().any(|folder| crate::in_use::is_in(&program, folder)))
    }

    fn full_place(&self) -> String {
        match self.kind {
            Kind::Startup => format!(r"HKEY_CURRENT_USER\{STARTUP}\{}", self.place),
            Kind::AppPath => format!(r"HKEY_CURRENT_USER\{APP_PATHS}\{}", self.place),
            _ => self.place.clone(),
        }
    }
}

/// Startup entries and App Paths lie in one key each: anything else isn't one, whatever it is called.
fn name_in<'a>(key: &str, place: &'a str) -> Option<&'a str> {
    let name = place.strip_prefix(&format!(r"HKEY_CURRENT_USER\{key}\"))?;
    (!name.is_empty() && !name.contains('\\')).then_some(name)
}

/// Looks again at one that was found earlier.
pub fn still_opens_nothing(leftover: &Leftover) -> bool {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let is_there = match leftover.kind {
        Kind::Shortcut => Path::new(&leftover.place).is_file(),
        Kind::Task => task_file(&leftover.place).is_some_and(|file| file.is_file()),
        Kind::Startup => name_in(STARTUP, &leftover.place).is_some_and(|name| {
            let key = user.open_subkey(STARTUP);
            key.is_ok_and(|key| key.get_raw_value(name).is_ok())
        }),
        Kind::AppPath => name_in(APP_PATHS, &leftover.place)
            .is_some_and(|name| user.open_subkey(format!(r"{APP_PATHS}\{name}")).is_ok()),
        Kind::Folder | Kind::RegistryKey => false,
    };
    let program = leftover.program.as_deref().map(Path::new);
    is_there && program.is_some_and(|program| matches!(program.try_exists(), Ok(false)))
}

/// Whether one that was found earlier still opens the same program that is gone. `now`: all there are now.
pub fn is_as_shown(leftover: &Leftover, now: &[Pointer]) -> bool {
    let is_it =
        |left: Leftover| left.kind == leftover.kind && left.place == leftover.place && left.program == leftover.program;
    !is_pointer(leftover) || now.iter().filter_map(Pointer::as_leftover).any(is_it)
}

pub fn is_pointer(leftover: &Leftover) -> bool {
    !matches!(leftover.kind, Kind::Folder | Kind::RegistryKey)
}

fn is_own_file(file: &Path) -> bool {
    !folders::is_link(file) && folders::may_delete(file)
}

fn has_drive(program: &Path) -> bool {
    program.ancestors().last().is_some_and(Path::exists)
}

/// Windows keeps each task in a file, with the same rights as the task.
fn task_file(task: &str) -> Option<PathBuf> {
    let windows = known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Windows)?;
    Some(windows.join(r"System32\Tasks").join(task.trim_start_matches('\\')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer(kind: Kind, place: &str, opens: &str) -> Pointer {
        Pointer {
            kind,
            place: place.into(),
            opens: opens.into(),
        }
    }

    /// The real script: it only reads.
    #[test]
    fn the_script_reads_this_pc() {
        let found = read().unwrap();
        assert!(found.iter().all(|pointer| !pointer.place.is_empty()));
        assert!(!found.iter().any(|pointer| pointer.place.starts_with(r"\Microsoft\")));
    }

    /// Runs the script's own function on made-up tasks.
    #[test]
    fn a_task_that_does_more_than_open_one_program_is_left_out() {
        let (functions, _) = SCRIPT.split_once("# One kind that can't be read").unwrap();
        let made_up = r"
            function New-Task($path, $actions) { [pscustomobject]@{ Path = $path; Definition = @{ Actions = $actions } } }
            $player, $backup, $message = @{ Type = 0; Path = 'C:\player.exe' }, @{ Type = 0; Path = 'C:\backup.exe' }, @{ Type = 6 }
            $folder = [pscustomobject]@{}
            $folder | Add-Member ScriptMethod GetFolders { @() }
            $folder | Add-Member ScriptMethod GetTasks {
                New-Task '\One' @($player); New-Task '\Two' @($player, $backup); New-Task '\Both' @($player, $message) }
            ConvertTo-Json @(Get-Tasks $folder) -Compress";
        let json = powershell::run(&format!("{functions}{made_up}"), &[]).unwrap();
        let found: Vec<Pointer> = serde_json::from_str(json.trim()).unwrap();
        assert_eq!(found, [pointer(Kind::Task, r"\One", r"C:\player.exe")]);
    }

    #[test]
    fn a_startup_entry_stays_behind_once_its_program_is_gone() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("Example Player.exe");
        std::fs::write(&program, "").unwrap();
        let entry = pointer(
            Kind::Startup,
            "Example",
            &format!("\"{}\" /background", program.display()),
        );
        assert!(entry.works());
        assert_eq!(entry.as_leftover(), None);
        assert!(entry.opens_from(&[folder.path().to_path_buf()]));
        assert!(!entry.opens_from(&[folder.path().join("Example")]));

        std::fs::remove_file(&program).unwrap();
        let left = entry.as_leftover().unwrap();
        assert_eq!(
            left.place,
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run\Example"
        );
        assert_eq!(left.program.as_deref(), program.to_str());
        assert!(!still_opens_nothing(&left), "no such entry in the registry");
    }

    #[test]
    fn a_startup_entry_that_opens_another_program_by_now_isnt_the_one_shown() {
        let folder = tempfile::tempdir().unwrap();
        let (gone, new) = (folder.path().join("old.exe"), folder.path().join("new.exe"));
        std::fs::write(&new, "").unwrap();
        let entry = |opens: &Path| pointer(Kind::Startup, "Example", opens.to_str().unwrap());
        let left = entry(&gone).as_leftover().unwrap();
        assert!(is_as_shown(&left, &[entry(&new), entry(&gone)]));
        assert!(!is_as_shown(&left, &[entry(&new)]), "works again");
        assert!(!is_as_shown(&left, &[]), "gone, or it can't be read");
        let folder = Leftover::new(Kind::Folder, r"C:\Example".into(), Reason::Empty);
        assert!(is_as_shown(&folder, &[]), "opens nothing anyway");
    }

    #[test]
    fn only_what_lies_directly_in_windows_own_key_is_a_startup_entry() {
        let run = format!(r"HKEY_CURRENT_USER\{STARTUP}");
        assert_eq!(
            name_in(STARTUP, &format!(r"{run}\Example Player")),
            Some("Example Player")
        );
        for place in [
            format!(r"{run}\"),
            format!(r"{run}\a\b"),
            run,
            r"HKEY_CURRENT_USER\Software\Example".into(),
        ] {
            assert_eq!(name_in(STARTUP, &place), None, "{place}");
        }
    }

    #[test]
    fn a_shortcut_goes_from_the_list_when_it_or_its_program_changes() {
        let folder = tempfile::tempdir().unwrap();
        let (file, program) = (folder.path().join("Example.lnk"), folder.path().join("example.exe"));
        std::fs::write(&file, "").unwrap();
        let shortcut = pointer(Kind::Shortcut, file.to_str().unwrap(), program.to_str().unwrap());
        let left = shortcut.as_leftover().unwrap();
        assert!(still_opens_nothing(&left));
        std::fs::write(&program, "").unwrap();
        assert!(!still_opens_nothing(&left), "installed again");
        std::fs::remove_file(&program).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(!still_opens_nothing(&left), "deleted by hand");
    }

    #[test]
    fn a_program_that_may_only_be_out_of_reach_is_not_gone() {
        for opens in [r"example.exe", r"\\server\apps\example.exe", "", "notepad"] {
            assert_eq!(pointer(Kind::Startup, "Example", opens).as_leftover(), None, "{opens}");
        }
        let unused = ('D'..='Z').find(|letter| !Path::new(&format!(r"{letter}:\")).exists());
        if let Some(letter) = unused {
            let opens = format!(r"{letter}:\Apps\example.exe");
            assert_eq!(pointer(Kind::Startup, "Example", &opens).as_leftover(), None);
        }
    }

    #[test]
    fn what_needs_administrator_rights_is_left_out() {
        let task = pointer(Kind::Task, r"\No such task of WinOrchard", r"C:\gone\example.exe");
        assert_eq!(task.as_leftover(), None);
    }
}
