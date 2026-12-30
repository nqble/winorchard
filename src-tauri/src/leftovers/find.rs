//! Finds what an uninstalled app left behind. The evidence is what Windows itself said about the app before it went: its
//! uninstall entry, and what opened a program in its folder. Names only count when they match as a whole (`names.rs`),
//! and every folder and key has to pass `guard.rs`. The reasoning is in `docs/proposals/uninstall.md`, section 3.

use std::fs;
use std::path::{Path, PathBuf};

use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_RoamingAppData};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use super::folders::{is_link, known_folder, may_delete};
use super::guard::{Guard, is_shared_name};
use super::pointers::Pointer;
use super::{Kind, Leftover, Reason, names};
use crate::in_use::{folders_named_by, is_in};
use crate::uninstall::entries::Entry;

/// Counting a folder with more files than this would hold up the queue; its size is then left out.
const MOST_COUNTED: usize = 50_000;

/// Where apps keep their settings and data for this account.
pub struct Places {
    pub folders: Vec<PathBuf>,
    /// Below `HKEY_CURRENT_USER`.
    pub registry: String,
}

impl Places {
    pub fn of_this_pc() -> Self {
        let data = [FOLDERID_RoamingAppData, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow];
        let mut folders: Vec<PathBuf> = data.iter().filter_map(known_folder).collect();
        folders.extend(known_folder(&FOLDERID_LocalAppData).map(|local| local.join("Programs")));
        Self {
            folders,
            registry: "Software".into(),
        }
    }
}

/// `gone`: the app's entry, and those of its parts that went with it. `pointers`: what opened a program before, and is
/// still there.
pub fn find(gone: &[Entry], pointers: &[Pointer], places: &Places, guard: &Guard) -> Vec<Leftover> {
    let folders_of = |entry: &Entry| folders_named_by(&entry.folder, &[&entry.uninstall, &entry.icon]);
    let own_folders: Vec<PathBuf> = gone.iter().flat_map(folders_of).collect();
    let opened_it = pointers.iter().filter(|pointer| pointer.opens_from(&own_folders));
    let mut found: Vec<Leftover> = opened_it.filter_map(Pointer::as_leftover).collect();
    for entry in gone {
        found.extend(install_folder(entry, guard));
        found.extend(data_folders(entry, &own_folders, places, guard));
        found.extend(registry_keys(entry, places, guard));
    }
    without_repeats(found)
}

/// Looks again at what was found earlier: anything may have happened since.
pub fn is_still_there(leftover: &Leftover, guard: &Guard) -> bool {
    match leftover.kind {
        Kind::Folder => {
            let folder = guard.folder(Path::new(&leftover.place));
            folder.is_some_and(|folder| (leftover.reason == Reason::Empty) != Contents::of(&folder).has_files)
        }
        Kind::RegistryKey => {
            let path = leftover.place.split_once('\\').map(|(_, path)| path);
            path.is_some_and(|path| RegKey::predef(HKEY_CURRENT_USER).open_subkey(path).is_ok())
        }
        _ => super::pointers::still_opens_nothing(leftover),
    }
}

fn install_folder(entry: &Entry, guard: &Guard) -> Option<Leftover> {
    let folder = guard.folder(Path::new(entry.folder.trim().trim_matches('"')))?;
    may_delete(&folder).then(|| describe(&folder, Reason::InstalledHere))
}

/// Folders with the app's whole name: inside one with its publisher's name, or alone if the name is long enough not to
/// be anyone else's by chance. One of the app's own folders, or one around it, counts as the install folder.
fn data_folders(entry: &Entry, own_folders: &[PathBuf], places: &Places, guard: &Guard) -> Vec<Leftover> {
    let mut found = Vec::new();
    for place in &places.folders {
        for name in names_to_try(entry, guard) {
            let Some(folder) = guard.folder(&place.join(name)) else {
                continue;
            };
            let holds_app = own_folders.iter().any(|own| is_in(own, &folder));
            let reason = if holds_app {
                Reason::InstalledHere
            } else {
                Reason::NamedAfterApp
            };
            if may_delete(&folder) {
                found.push(describe(&folder, reason));
            }
        }
    }
    found
}

fn registry_keys(entry: &Entry, places: &Places, guard: &Guard) -> Vec<Leftover> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let paths = names_to_try(entry, guard).into_iter();
    let paths = paths.map(|name| format!(r"{}\{name}", places.registry));
    paths
        .filter(|path| user.open_subkey(path).is_ok())
        .map(|path| {
            let place = format!(r"HKEY_CURRENT_USER\{path}");
            Leftover::new(Kind::RegistryKey, place, Reason::NamedAfterApp)
        })
        .collect()
}

/// `Publisher\App` and `App`, in the ways both may be written. None when an installed app goes by the name too.
fn names_to_try(entry: &Entry, guard: &Guard) -> Vec<String> {
    if !guard.is_name_free(&entry.name) {
        return Vec::new();
    }
    let mut tried = Vec::new();
    let publishers = names::of_publisher(&entry.publisher).into_iter();
    for publisher in publishers.filter(|name| !is_shared_name(name)) {
        let inside = names::of_app_inside(&entry.name, &entry.publisher);
        tried.extend(inside.iter().map(|app| format!(r"{publisher}\{app}")));
    }
    let is_own_publisher = |name: &str| names::is_same(names::publisher(&entry.publisher), name);
    let alone = names::of_app(&entry.name).into_iter();
    tried.extend(alone.filter(|name| {
        let is_long_enough = name.contains(' ');
        is_long_enough && !is_shared_name(name) && !is_own_publisher(name) && !guard.is_publisher(name)
    }));
    tried
}

fn describe(folder: &Path, reason: Reason) -> Leftover {
    let contents = Contents::of(folder);
    let reason = if contents.has_files { reason } else { Reason::Empty };
    Leftover {
        bytes: contents.bytes.filter(|_| contents.has_files),
        ..Leftover::new(Kind::Folder, folder.to_string_lossy().into_owned(), reason)
    }
}

/// Each place once. A folder inside another one that is listed goes with it; and a folder around the install folder is
/// treated like the install folder, so that one is never removed by way of its parent.
fn without_repeats(found: Vec<Leftover>) -> Vec<Leftover> {
    let mut kept: Vec<Leftover> = Vec::new();
    for mut leftover in found {
        if leftover.kind != Kind::Folder {
            if !kept
                .iter()
                .any(|known| known.kind == leftover.kind && names::is_same(&known.place, &leftover.place))
            {
                kept.push(leftover);
            }
            continue;
        }
        let is_folder_in = |one: &Leftover, other: &Leftover| {
            one.kind == Kind::Folder
                && other.kind == Kind::Folder
                && is_in(Path::new(&one.place), Path::new(&other.place))
        };
        if let Some(around) = kept.iter_mut().find(|known| is_folder_in(&leftover, known)) {
            if leftover.reason == Reason::InstalledHere {
                around.reason = Reason::InstalledHere;
            }
            continue;
        }
        let holds_install_folder =
            |known: &Leftover| known.reason == Reason::InstalledHere && is_folder_in(known, &leftover);
        if kept.iter().any(holds_install_folder) {
            leftover.reason = Reason::InstalledHere;
        }
        kept.retain(|known| !is_folder_in(known, &leftover));
        kept.push(leftover);
    }
    kept
}

/// What lies in a folder, at any depth.
#[derive(Debug, PartialEq)]
pub struct Contents {
    /// Also true when part of it can't be read, and for a link: something is there.
    pub has_files: bool,
    /// `None` when there is too much to count.
    pub bytes: Option<f64>,
}

impl Contents {
    pub fn of(folder: &Path) -> Self {
        let mut waiting = vec![folder.to_path_buf()];
        let (mut files, mut bytes) = (0, 0.0);
        while let Some(folder) = waiting.pop() {
            let Ok(inside) = fs::read_dir(&folder) else {
                files += 1;
                continue;
            };
            for item in inside.flatten() {
                let path = item.path();
                if item.file_type().is_ok_and(|kind| kind.is_dir()) && !is_link(&path) {
                    waiting.push(path);
                    continue;
                }
                files += 1;
                bytes += item.metadata().map(|found| found.len() as f64).unwrap_or_default();
            }
            if files > MOST_COUNTED {
                return Self {
                    has_files: true,
                    bytes: None,
                };
            }
        }
        Self {
            has_files: files > 0,
            bytes: Some(bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::guard::tests::Pc;
    use super::*;
    use crate::uninstall::entries::{Place, tests::entry};

    fn app(name: &str, folder: &Path) -> Entry {
        Entry {
            publisher: "Example Software Inc.".into(),
            folder: folder.to_string_lossy().into_owned(),
            uninstall: String::new(),
            ..entry(Place::User, name, name)
        }
    }

    fn places(pc: &Pc) -> Places {
        Places {
            folders: vec![pc.folder("Data")],
            registry: format!(
                r"Software\WinOrchard tests\{}",
                pc.root.file_name().unwrap().to_string_lossy()
            ),
        }
    }

    fn with_file(folder: &Path) {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("settings.json"), "12345").unwrap();
    }

    fn reasons(found: &[Leftover]) -> Vec<(&Path, Reason)> {
        found.iter().map(|item| (Path::new(&item.place), item.reason)).collect()
    }

    #[test]
    fn one_of_two_apps_by_a_publisher_goes_and_only_its_own_data_is_found() {
        let pc = Pc::new();
        let player = pc.root.join(r"Data\Example Software\Example Player");
        let editor = pc.root.join(r"Data\Example Software\Example Editor");
        let alone = pc.root.join(r"Data\Example Player");
        for folder in [&player, &editor, &alone, &pc.root.join(r"Data\Example")] {
            with_file(folder);
        }
        let guard = pc.guard(vec![app("Example Editor", Path::new(""))]);
        let gone = [app("Example Player 5.2 (64-bit)", Path::new(""))];
        let found = find(&gone, &[], &places(&pc), &guard);
        let expected = [
            (player.as_path(), Reason::NamedAfterApp),
            (alone.as_path(), Reason::NamedAfterApp),
        ];
        assert_eq!(reasons(&found), expected);
        assert_eq!(found[0].bytes, Some(5.0));
    }

    #[test]
    fn a_publishers_own_folder_is_never_found_even_when_empty_or_named_like_the_app() {
        let pc = Pc::new();
        pc.folder(r"Data\Example Software");
        let gone = [app("Example Software", Path::new(""))];
        assert_eq!(find(&gone, &[], &places(&pc), &pc.guard(Vec::new())), []);
    }

    #[test]
    fn a_single_word_or_a_name_still_in_use_finds_nothing() {
        let pc = Pc::new();
        with_file(&pc.root.join(r"Data\Player"));
        with_file(&pc.root.join(r"Data\Example Player"));
        assert_eq!(
            find(
                &[app("Player", Path::new(""))],
                &[],
                &places(&pc),
                &pc.guard(Vec::new())
            ),
            []
        );
        let guard = pc.guard(vec![app("Example Player Beta", Path::new(""))]);
        assert_eq!(
            find(&[app("Example Player", Path::new(""))], &[], &places(&pc), &guard),
            []
        );
    }

    #[test]
    fn someones_own_files_beside_the_app_are_marked_as_its_folder() {
        let pc = Pc::new();
        let folder = pc.folder("Work");
        let gone = [app("Example Player", &folder)];
        let guard = pc.guard(Vec::new());
        fs::create_dir_all(folder.join("empty inside")).unwrap();
        assert_eq!(
            reasons(&find(&gone, &[], &places(&pc), &guard)),
            [(folder.as_path(), Reason::Empty)]
        );
        with_file(&folder.join("My project"));
        let found = find(&gone, &[], &places(&pc), &guard);
        assert_eq!(reasons(&found), [(folder.as_path(), Reason::InstalledHere)]);
    }

    /// Otherwise the install folder could be removed by way of the folder around it.
    #[test]
    fn a_folder_around_the_install_folder_counts_as_the_install_folder() {
        let pc = Pc::new();
        let around = pc.root.join(r"Data\Example Player");
        with_file(&around.join("app"));
        with_file(&around);
        let gone = [app("Example Player", &around.join("app"))];
        let found = find(&gone, &[], &places(&pc), &pc.guard(Vec::new()));
        assert_eq!(reasons(&found), [(around.as_path(), Reason::InstalledHere)]);
    }

    /// Many entries name no folder, only the uninstaller in it.
    #[test]
    fn an_install_folder_only_its_uninstaller_names_cant_be_removed_either() {
        let pc = Pc::new();
        let folder = pc.root.join(r"Data\Example Player");
        with_file(&folder);
        for uninstaller in ["uninstall.exe", r"app\uninstall.exe"] {
            let mut gone = app("Example Player", Path::new(""));
            gone.uninstall = format!("\"{}\" /S", folder.join(uninstaller).display());
            let found = find(&[gone], &[], &places(&pc), &pc.guard(Vec::new()));
            assert_eq!(reasons(&found), [(folder.as_path(), Reason::InstalledHere)]);
        }
    }

    /// The app's data folder is found before the folder its part was installed in.
    #[test]
    fn a_folder_around_the_install_folder_of_a_part_counts_as_one_too() {
        let pc = Pc::new();
        let around = pc.root.join(r"Data\Example Player");
        with_file(&around.join("codecs"));
        let named = app("Example Codecs", &around.join("codecs"));
        let mut only_by_uninstaller = app("Example Codecs", Path::new(""));
        only_by_uninstaller.uninstall = around.join(r"codecs\uninstall.exe").to_string_lossy().into_owned();
        for part in [named, only_by_uninstaller] {
            let gone = [app("Example Player", Path::new("")), part];
            let found = find(&gone, &[], &places(&pc), &pc.guard(Vec::new()));
            assert_eq!(reasons(&found), [(around.as_path(), Reason::InstalledHere)]);
        }
    }

    #[test]
    fn what_opened_the_app_is_found_once_its_program_is_gone() {
        let pc = Pc::new();
        let folder = pc.folder(r"Data\Example Player");
        let pointer = |place: &str, program: PathBuf| Pointer {
            kind: Kind::Startup,
            place: place.into(),
            opens: format!("\"{}\"", program.display()),
        };
        fs::write(folder.join("still here.exe"), "").unwrap();
        let pointers = [
            pointer("gone", folder.join("player.exe")),
            pointer("works", folder.join("still here.exe")),
            pointer("another app's", pc.root.join("other.exe")),
        ];
        let found = find(
            &[app("Example Player", &folder)],
            &pointers,
            &places(&pc),
            &pc.guard(Vec::new()),
        );
        let names: Vec<_> = found.iter().filter(|item| item.kind == Kind::Startup).collect();
        assert_eq!(names.len(), 1);
        assert!(names[0].place.ends_with(r"\Run\gone"));
    }

    /// On a key of its own under `HKCU\Software`, deleted afterwards.
    #[test]
    fn registry_keys_are_found_and_leave_the_list_when_deleted() {
        let pc = Pc::new();
        let (places, guard) = (places(&pc), pc.guard(Vec::new()));
        let user = RegKey::predef(HKEY_CURRENT_USER);
        for key in ["Example Software\\Example Player", "Example Software\\Example Editor"] {
            user.create_subkey(format!(r"{}\{key}", places.registry)).unwrap();
        }
        let found = find(&[app("Example Player", Path::new(""))], &[], &places, &guard);
        let was_there = found.iter().all(|item| is_still_there(item, &guard));
        user.delete_subkey_all(&places.registry).unwrap();
        let _ = user.delete_subkey(r"Software\WinOrchard tests");
        assert_eq!(found.len(), 1);
        assert!(found[0].place.ends_with(r"\Example Software\Example Player"));
        assert!(was_there && !is_still_there(&found[0], &guard));
    }

    #[test]
    fn an_empty_folder_leaves_the_list_once_something_is_in_it() {
        let pc = Pc::new();
        let folder = pc.folder("Work");
        let guard = pc.guard(Vec::new());
        let found = find(&[app("Example Player", &folder)], &[], &places(&pc), &guard);
        assert!(is_still_there(&found[0], &guard));
        with_file(&folder);
        assert!(!is_still_there(&found[0], &guard));
    }
}
