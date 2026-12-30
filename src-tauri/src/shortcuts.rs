//! Installing an app without its desktop shortcut or Start menu entry, and updating one without a desktop shortcut
//! coming back. Installers decide about these themselves and
//! have no common switch for it, so WinOrchard looks before and after and removes the new ones that aren't
//! wanted. Those in the folders all accounts share need administrator rights: the queue collects them and asks once
//! (`elevated::delete_shared_shortcuts`). Microsoft Store apps are always in the Start menu; they have no such file.

use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Storage::FileSystem::DELETE;

use crate::debug;
use crate::in_use::is_in;
use crate::leftovers::{Problem, recycle_bin};
use crate::winget::Action;

/// Start menu folders are one or two levels deep; this only guards against a folder that links back to itself.
const MAX_DEPTH: usize = 5;
/// Programs that start with Windows. Not a Start menu entry, so never touched.
const AUTOSTART_FOLDER: &str = "Startup";

/// What an app may add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Shortcuts {
    pub desktop: bool,
    pub start_menu: bool,
}

struct Folder {
    root: PathBuf,
    /// The Start menu has folders in it; on the desktop, only what lies on it counts.
    is_start_menu: bool,
}

/// The shortcuts there were before an install or update, in the folders where new ones aren't wanted.
pub struct Before {
    folders: Vec<Folder>,
    known: Vec<PathBuf>,
    /// Folders that couldn't be read then: what is in them may have been there all along.
    unread: Vec<PathBuf>,
    action: Action,
}

impl Before {
    /// `None` when every shortcut is welcome, or none can be new.
    pub fn look(app: &AppHandle, action: Action, wanted: Shortcuts) -> Option<Self> {
        let wanted = wanted_after(action, wanted);
        if action == Action::Uninstall || (wanted.desktop && wanted.start_menu) {
            return None;
        }
        Some(Self::look_in(unwanted_folders(app, wanted), action))
    }

    fn look_in(folders: Vec<Folder>, action: Action) -> Self {
        let mut unread = Vec::new();
        let known = folders
            .iter()
            .flat_map(|folder| shortcuts_in(folder, &mut unread))
            .collect();
        Self {
            folders,
            known,
            unread,
            action,
        }
    }

    /// Puts the shortcuts that are new since in the Recycle Bin. Returns those that need administrator rights.
    pub fn remove_new(&self) -> Vec<PathBuf> {
        self.remove_new_with(put_in_bin)
    }

    fn remove_new_with(&self, remove: impl Fn(&Path) -> io::Result<()>) -> Vec<PathBuf> {
        let mut need_admin = Vec::new();
        // An update may also move its shortcut to the other desktop.
        if self.action == Action::Update && self.folders.iter().any(|folder| self.one_is_gone(folder)) {
            return need_admin;
        }
        for folder in &self.folders {
            if self.one_is_gone(folder) {
                continue;
            }
            for file in shortcuts_in(folder, &mut Vec::new()) {
                // In any capitals: an installer may write "App.lnk" anew as "APP.lnk", and to Windows that is one file.
                if self.known.iter().chain(&self.unread).any(|old| is_in(&file, old)) {
                    continue;
                }
                match remove(&file) {
                    Ok(()) => {
                        debug::log(&format!("Removed the new shortcut {}", file.display()));
                        remove_empty_folder(&file, &folder.root);
                    }
                    Err(error) if error.kind() == io::ErrorKind::PermissionDenied => need_admin.push(file),
                    Err(error) => debug::problem(&format!("Removing the shortcut {}: {error}", file.display())),
                }
            }
        }
        need_admin
    }

    /// An update that renames its shortcut ("App 5.1" to "App 5.3") deletes the one the user kept: the new one stays. So
    /// does one the person renames meanwhile.
    fn one_is_gone(&self, folder: &Folder) -> bool {
        self.known
            .iter()
            .any(|file| is_in(file, &folder.root) && !file.exists())
    }
}

/// One the person made meanwhile looks just like the app's: from the bin it can come back.
fn put_in_bin(file: &Path) -> io::Result<()> {
    // Only asks for the right to delete it: the bin doesn't say whether that is what was missing.
    fs::OpenOptions::new().access_mode(DELETE).open(file)?;
    match recycle_bin::put_in(file) {
        Ok(_) => Ok(()),
        // The bin is turned off, or its drive has none: Windows itself deletes for good there.
        Err(Problem::TooBig) => fs::remove_file(file),
        Err(problem) => Err(io::Error::other(format!("{problem:?}"))),
    }
}

/// An update may rename its Start menu entry, or add one for a new program: those are left alone.
fn wanted_after(action: Action, wanted: Shortcuts) -> Shortcuts {
    Shortcuts {
        start_menu: wanted.start_menu || action == Action::Update,
        ..wanted
    }
}

fn unwanted_folders(app: &AppHandle, wanted: Shortcuts) -> Vec<Folder> {
    let in_variable = |name: &str, rest: &str| std::env::var_os(name).map(|base| PathBuf::from(base).join(rest));
    let mut folders = Vec::new();
    let mut add =
        |root: Option<PathBuf>, is_start_menu| folders.extend(root.map(|root| Folder { root, is_start_menu }));
    if !wanted.desktop {
        // Asked from Windows: OneDrive may have moved it.
        add(app.path().desktop_dir().ok(), false);
        add(in_variable("PUBLIC", "Desktop"), false);
    }
    if !wanted.start_menu {
        add(in_variable("APPDATA", r"Microsoft\Windows\Start Menu"), true);
        add(in_variable("ProgramData", r"Microsoft\Windows\Start Menu"), true);
    }
    folders
}

fn shortcuts_in(folder: &Folder, unread: &mut Vec<PathBuf>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect(
        &folder.root,
        if folder.is_start_menu { MAX_DEPTH } else { 0 },
        &mut found,
        unread,
    );
    found
}

fn collect(folder: &Path, levels_below: usize, found: &mut Vec<PathBuf>, unread: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).and_then(Iterator::collect::<io::Result<Vec<_>>>);
    let Ok(entries) = entries else {
        unread.push(folder.into());
        return;
    };
    for entry in entries {
        let path = entry.path();
        // Doesn't follow links, so nothing outside these folders is ever found.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && is_shortcut(&path) {
            found.push(path);
        } else if kind.is_dir() && levels_below > 0 && !entry.file_name().eq_ignore_ascii_case(AUTOSTART_FOLDER) {
            collect(&path, levels_below - 1, found, unread);
        }
    }
}

fn is_shortcut(path: &Path) -> bool {
    path.extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("lnk") || kind.eq_ignore_ascii_case("url"))
}

/// An app's own folder in the Start menu goes with its last shortcut. Windows refuses to remove one with files in it.
fn remove_empty_folder(file: &Path, root: &Path) {
    if let Some(folder) = file.parent()
        && folder != root
        && folder.file_name().is_some_and(|name| name != "Programs")
    {
        let _ = fs::remove_dir(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the real Recycle Bin.
    fn remove_new(before: &Before) -> Vec<PathBuf> {
        before.remove_new_with(|file| fs::remove_file(file))
    }

    fn touch(path: PathBuf) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        path
    }

    fn look(root: &Path, is_start_menu: bool) -> Before {
        look_before(Action::Install, root, is_start_menu)
    }

    fn look_before(action: Action, root: &Path, is_start_menu: bool) -> Before {
        let root = root.into();
        Before::look_in(vec![Folder { root, is_start_menu }], action)
    }

    #[test]
    fn a_desktop_shortcut_an_update_puts_back_goes() {
        let desktop = tempfile::tempdir().unwrap();
        let other = touch(desktop.path().join("Other.lnk"));
        let before = look_before(Action::Update, desktop.path(), false);
        let back = touch(desktop.path().join("App.lnk"));
        assert!(remove_new(&before).is_empty());
        assert!(!back.exists() && other.exists());
    }

    #[test]
    fn a_desktop_shortcut_an_update_renames_stays() {
        let desktop = tempfile::tempdir().unwrap();
        let old = touch(desktop.path().join("App 5.1.lnk"));
        let before = look_before(Action::Update, desktop.path(), false);
        fs::remove_file(old).unwrap();
        let new = touch(desktop.path().join("App 5.3.lnk"));
        remove_new(&before);
        assert!(new.exists());
    }

    #[test]
    fn updates_leave_the_start_menu_alone() {
        let none = Shortcuts {
            desktop: false,
            start_menu: false,
        };
        assert_eq!(wanted_after(Action::Install, none), none);
        let after_update = wanted_after(Action::Update, none);
        assert!(after_update.start_menu && !after_update.desktop);
    }

    #[test]
    fn only_new_shortcuts_leave_the_desktop() {
        let desktop = tempfile::tempdir().unwrap();
        let old = touch(desktop.path().join("Old.lnk"));
        let before = look(desktop.path(), false);
        let new = touch(desktop.path().join("New.LNK"));
        let document = touch(desktop.path().join("Notes.txt"));
        let in_a_folder = touch(desktop.path().join("My folder").join("Mine.lnk"));
        assert!(remove_new(&before).is_empty());
        assert!(!new.exists());
        assert!(old.exists() && document.exists() && in_a_folder.exists());
    }

    /// Uses the real Recycle Bin, and takes the shortcut out again. The person may have made it during the install.
    #[test]
    fn a_new_shortcut_goes_to_the_bin_and_can_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let desktop = fs::canonicalize(folder.path()).unwrap();
        let desktop = PathBuf::from(desktop.to_str().unwrap().trim_start_matches(r"\\?\"));
        let before = look(&desktop, false);
        let new = touch(desktop.join("New.lnk"));
        fs::write(&new, "made meanwhile").unwrap();
        assert!(before.remove_new().is_empty());
        assert!(!new.exists());
        let in_bin = recycle_bin::find(&new).expect("it is in the bin");
        recycle_bin::take_out(&in_bin, &new).unwrap();
        assert_eq!(fs::read_to_string(&new).unwrap(), "made meanwhile");
    }

    #[test]
    fn a_shortcut_someone_renames_during_an_install_stays() {
        let (desktop, shared) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mine = touch(desktop.path().join("Old name.lnk"));
        let folders = [&desktop, &shared].map(|folder| Folder {
            root: folder.path().into(),
            is_start_menu: false,
        });
        let before = Before::look_in(folders.into(), Action::Install);
        let renamed = desktop.path().join("My name.lnk");
        fs::rename(mine, &renamed).unwrap();
        let unwanted = touch(shared.path().join("App.lnk"));
        assert!(remove_new(&before).is_empty());
        assert!(renamed.exists());
        assert!(!unwanted.exists(), "nothing was renamed there");
    }

    /// The desktop may lie on a drive that is out of reach for a moment.
    #[test]
    fn nothing_goes_from_a_folder_that_couldnt_be_read_before() {
        let place = tempfile::tempdir().unwrap();
        let desktop = place.path().join("Desktop");
        for action in [Action::Install, Action::Update] {
            let before = look_before(action, &desktop, false);
            let mine = touch(desktop.join("Mine.lnk"));
            assert!(remove_new(&before).is_empty());
            assert!(mine.exists(), "it may have been there all along");
            fs::remove_dir_all(&desktop).unwrap();
        }
    }

    /// To Windows "App.lnk" and "APP.lnk" are the same file.
    #[test]
    fn a_shortcut_that_comes_back_in_other_capitals_isnt_new() {
        let desktop = tempfile::tempdir().unwrap();
        for action in [Action::Install, Action::Update] {
            let mine = touch(desktop.path().join("Example App.lnk"));
            let before = look_before(action, desktop.path(), false);
            fs::remove_file(&mine).unwrap();
            touch(desktop.path().join("EXAMPLE App.lnk"));
            assert!(remove_new(&before).is_empty());
            assert!(mine.exists());
            fs::remove_file(&mine).unwrap();
        }
    }

    #[test]
    fn a_new_start_menu_folder_goes_too_but_not_one_still_in_use() {
        let start = tempfile::tempdir().unwrap();
        let programs = start.path().join("Programs");
        let old = touch(programs.join("Suite").join("Old.lnk"));
        let before = look(start.path(), true);
        touch(programs.join("Suite").join("New.lnk"));
        touch(programs.join("App").join("App.lnk"));
        touch(programs.join("App").join("Website.url"));
        assert!(remove_new(&before).is_empty());
        assert!(!programs.join("App").exists());
        assert!(!programs.join("Suite").join("New.lnk").exists() && old.exists());
    }

    #[test]
    fn programs_that_start_with_windows_are_left_alone() {
        let start = tempfile::tempdir().unwrap();
        let before = look(start.path(), true);
        let autostart = touch(start.path().join("Programs").join("Startup").join("App.lnk"));
        remove_new(&before);
        assert!(autostart.exists());
    }
}
