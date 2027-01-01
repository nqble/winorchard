//! What an uninstalled app left behind. The queue looks before and after an uninstall (`Before`): the entry that left
//! Windows' list of programs is the app, and its details say where to look (`find.rs`). The lists are kept until the
//! person has dealt with them, also over a restart. What they tick is removed (`remove.rs`) and can come back (`undo.rs`).
//! The reasoning is in `docs/proposals/uninstall.md`.

mod find;
mod folders;
mod guard;
mod journal;
pub mod lists;
pub mod names;
mod pointers;
pub mod recycle_bin;
mod registry;
mod remove;
pub mod samples;
mod tasks;
mod undo;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::queue::order::{self, Rank};
use crate::uninstall::entries::{self, Entry};
use crate::winget::{Action, Package, cache};
use crate::{debug, in_use};
use find::{Contents, Places};
use guard::Guard;
use pointers::Pointer;

/// Many uninstallers go on deleting files after their entry is gone: look again until nothing changes, but not for ever.
const LOOK_EVERY: Duration = Duration::from_secs(2);
const MOST_LOOKS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Folder,
    RegistryKey,
    Shortcut,
    Startup,
    AppPath,
    Task,
}

/// Why it is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// A folder without a single file.
    Empty,
    /// It opened a program of the app, and that is gone.
    OpensNothing,
    /// The app's own folder (or one around it) still has files in it. They may be the person's: never to be removed.
    InstalledHere,
    NamedAfterApp,
}

/// Why it is still there after Remove, or still gone after Undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// Not what was shown any more: something is in the empty folder, or another app uses it.
    Changed,
    InUse,
    /// Windows would have deleted it for good.
    TooBig,
    /// It couldn't be saved, so it wasn't removed.
    NoWayBack,
    /// Undo: something is there again.
    InTheWay,
    /// Undo: the Recycle Bin was emptied.
    NotInBin,
    /// Windows said no.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    /// Stays the same while its list is kept; the window names a row by it. 0 until it is on a list.
    pub number: u32,
    pub kind: Kind,
    /// The whole path, in the file system, the registry or Windows' Task Scheduler.
    pub place: String,
    pub reason: Reason,
    /// The program it opened.
    pub program: Option<String>,
    /// How much lies in a folder, if that could be counted.
    pub bytes: Option<f64>,
    /// What came of the last try to remove it or put it back.
    pub problem: Option<Problem>,
}

impl Leftover {
    fn new(kind: Kind, place: String, reason: Reason) -> Self {
        Self {
            number: 0,
            kind,
            place,
            reason,
            program: None,
            bytes: None,
            problem: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LeftBehind {
    /// The window names a list by this, never by a path.
    pub number: u32,
    pub app: Package,
    /// How Windows listed the app: if that comes back, the app is installed again.
    pub listed_as: String,
    /// Empty: WinOrchard looked and nothing stayed, or all of it was removed.
    pub items: Vec<Leftover>,
    /// What Undo can put back.
    pub removed: Vec<Leftover>,
    /// The file that says how (`journal.rs`), once something was removed.
    #[specta(skip)]
    journal: Option<String>,
}

/// What an uninstall left, on its way to a list.
pub struct Stayed {
    pub listed_as: String,
    pub items: Vec<Leftover>,
}

/// What there was before an uninstall.
pub struct Before {
    entries: Vec<Entry>,
    pointers: Vec<Pointer>,
}

impl Before {
    /// `None` when there is nothing to look for: Windows itself cleans up after Store apps, and runtimes belong to others.
    pub fn look(package: &Package, action: Action) -> Option<Self> {
        let is_store_app = package.id.to_ascii_uppercase().starts_with(r"MSIX\") || package.source == "msstore";
        if action != Action::Uninstall || is_store_app || order::rank(package) == Rank::Runtime {
            return None;
        }
        let mut pointers = pointers::read_all();
        pointers.retain(Pointer::works);
        Some(Self {
            entries: with_msi_folder(entries::all(), package, entries::msi_program_folder),
            pointers,
        })
    }

    /// `None` when Windows' list doesn't tell which app went: then nothing is certain enough to show.
    pub fn what_stayed(self, package: &Package) -> Option<Stayed> {
        let now = entries::all();
        let gone = gone_with(package, &self.entries, &now)?;
        wait_until_calm(&gone);
        let after = pointers::read_all();
        let mut still_there = self.pointers;
        still_there.retain(|pointer| after.contains(pointer));
        let guard = Guard::of_this_pc(now, other_apps(package));
        let mut found = find::find(&gone, &still_there, &Places::of_this_pc(), &guard);
        found.retain(|item| !is_in_use(item));
        debug::log(&format!("Left behind by {}: {}", package.id, count_by_kind(&found)));
        Some(Stayed {
            listed_as: gone.first()?.name.clone(),
            items: found,
        })
    }
}

/// An .msi's entry rarely says where the app lies. Its folder would then count as one only named after the app, which
/// can be removed with the person's files in it; an install folder can't.
fn with_msi_folder(
    mut entries: Vec<Entry>,
    package: &Package,
    program_folder: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<Entry> {
    let app = entries::of_app(&entries, &package.id, &package.name);
    let index = app.and_then(|app| entries.iter().position(|entry| std::ptr::eq(entry, app)));
    if let Some(entry) = index.map(|index| &mut entries[index])
        && entry.windows_installer
        && entry.folder.trim().is_empty()
        && let Some(folder) = program_folder(&entry.key)
    {
        entry.folder = folder.to_string_lossy().into_owned();
    }
    entries
}

/// A program that still runs from a folder shows that something else uses it.
fn is_in_use(item: &Leftover) -> bool {
    let is_data = item.kind == Kind::Folder && item.reason == Reason::NamedAfterApp;
    is_data && !in_use::programs_with_files_in(&[PathBuf::from(&item.place)]).is_empty()
}

/// The app's entry, then those of its parts: entries that left at the same time and share its publisher or folder.
fn gone_with(package: &Package, before: &[Entry], now: &[Entry]) -> Option<Vec<Entry>> {
    let is_there = |old: &Entry| now.iter().any(|entry| entry.place == old.place && entry.key == old.key);
    let gone: Vec<Entry> = before.iter().filter(|old| !is_there(old)).cloned().collect();
    let app =
        entries::of_app(&gone, &package.id, &package.name).or_else(|| entries::only_exact(&gone, &package.name))?;
    let is_part = |entry: &&Entry| {
        let same = |one: &str, other: &str| !one.is_empty() && names::is_same(one, other);
        let is_app = entry.place == app.place && entry.key == app.key;
        !is_app && (same(&entry.publisher, &app.publisher) || same(&entry.folder, &app.folder))
    };
    let mut all = vec![app.clone()];
    all.extend(gone.iter().filter(is_part).cloned());
    Some(all)
}

fn wait_until_calm(gone: &[Entry]) {
    let look = || {
        let folders = gone.iter().map(|entry| entry.folder.trim().trim_matches('"'));
        let folders = folders.filter(|folder| Path::new(folder).is_absolute());
        folders
            .map(|folder| Contents::of(Path::new(folder)))
            .collect::<Vec<_>>()
    };
    let mut before = look();
    for _ in 0..MOST_LOOKS {
        if !gone
            .iter()
            .any(|entry| Path::new(entry.folder.trim().trim_matches('"')).is_dir())
        {
            return;
        }
        std::thread::sleep(LOOK_EVERY);
        let now = look();
        if now == before {
            return;
        }
        before = now;
    }
}

/// As winget last listed them, without the one that went.
fn other_apps(package: &Package) -> Vec<String> {
    let known = cache::load(&cache::installed_file()).into_iter();
    known
        .filter(|app| !app.id.eq_ignore_ascii_case(&package.id))
        .map(|app| app.name)
        .collect()
}

/// For the log: paths hold the account's name.
fn count_by_kind(found: &[Leftover]) -> String {
    let count = |kinds: &[Kind]| found.iter().filter(|item| kinds.contains(&item.kind)).count();
    format!(
        "{} folders, {} registry keys, {} others",
        count(&[Kind::Folder]),
        count(&[Kind::RegistryKey]),
        count(&[Kind::Shortcut, Kind::Startup, Kind::AppPath, Kind::Task])
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uninstall::entries::{Place, tests::entry};

    fn package(id: &str, name: &str) -> Package {
        Package {
            name: name.into(),
            id: id.into(),
            version: "1".into(),
            available: None,
            source: "winget".into(),
        }
    }

    fn by(publisher: &str, entry: Entry) -> Entry {
        Entry {
            publisher: publisher.into(),
            ..entry
        }
    }

    /// Without its folder, an .msi app's install folder is shown as one only named after it, with a tick box.
    #[test]
    fn only_an_msi_app_without_a_folder_gets_the_one_windows_installer_knows() {
        let msi = |key, folder: &str| Entry {
            windows_installer: true,
            folder: folder.into(),
            ..entry(Place::Machine64, key, "Example Player")
        };
        let known = |_: &str| Some(PathBuf::from(r"C:\Apps\Example Player"));
        let folder_after = |entry: Entry, id: &str| {
            let name = id.replace('.', " ");
            let entries = with_msi_folder(vec![entry], &package(id, &name), known);
            entries[0].folder.clone()
        };
        assert_eq!(
            folder_after(msi("{1}", ""), "Example.Player"),
            r"C:\Apps\Example Player"
        );
        assert_eq!(folder_after(msi("{1}", r"D:\Player"), "Example.Player"), r"D:\Player");
        assert_eq!(folder_after(msi("{1}", ""), "Another.App"), "", "not the app at hand");
        let setup = entry(Place::Machine64, "player", "Example Player");
        assert_eq!(folder_after(setup, "Example.Player"), "", "no .msi");
    }

    #[test]
    fn the_entry_that_went_is_the_app_and_its_parts_go_with_it() {
        let user = |key, name| by("Example", entry(Place::User, key, name));
        let before = [
            user("player", "Example Player 5.2"),
            user("codecs", "Example Codecs"),
            user("editor", "Example Editor"),
            by("Someone", entry(Place::User, "chance", "Gone by chance")),
        ];
        let now = [before[2].clone()];
        let names = |name: &str| {
            let gone = gone_with(&package("Example.Player", name), &before, &now);
            gone.map(|gone| gone.into_iter().map(|entry| entry.key).collect::<Vec<_>>())
        };
        assert_eq!(names("Example Player"), Some(vec!["player".into(), "codecs".into()]));
        assert_eq!(names("Another App"), None, "nothing certain");
        assert_eq!(names("Example Editor"), None, "still there");
    }

    #[test]
    fn of_two_that_start_with_the_name_the_one_with_only_it_is_the_app() {
        let before = [
            entry(Place::User, "a", "Orchard"),
            entry(Place::User, "b", "Orchard Plugins"),
        ];
        let gone = gone_with(&package("Orchard.Orchard", "Orchard"), &before, &[]).unwrap();
        assert_eq!(gone[0].key, "a");
    }

    #[test]
    fn store_apps_runtimes_and_updates_arent_looked_at() {
        let look = |id: &str, action| Before::look(&package(id, "Example"), action).is_some();
        assert!(!look(r"MSIX\Example_1.0_x64__abc", Action::Uninstall));
        assert!(!look("Microsoft.DotNet.Runtime.8", Action::Uninstall));
        assert!(!look("Example.Player", Action::Update));
    }
}
