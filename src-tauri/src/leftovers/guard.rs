//! What is never shown as left behind, whatever the evidence says, and the checks that a path really is the place it
//! names. Every folder and key goes through here (`docs/proposals/uninstall.md`, "Never offered"). When in doubt the
//! answer is no.

use std::path::{Path, PathBuf};

use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Fonts, FOLDERID_LocalAppData,
    FOLDERID_LocalAppDataLow, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_ProgramData,
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Programs, FOLDERID_Public, FOLDERID_PublicDesktop,
    FOLDERID_RoamingAppData, FOLDERID_SavedGames, FOLDERID_StartMenu, FOLDERID_UserProgramFiles, FOLDERID_Videos,
    FOLDERID_Windows,
};

use super::folders::{known_folder, real_folder, synced_folders};
use super::names;
use crate::in_use::{folders_named_by, is_in, with_long_names};
use crate::uninstall::entries::Entry;

/// Folders and keys that belong to Windows or to many apps at once.
const SHARED_NAMES: [&str; 11] = [
    "Microsoft",
    "Windows",
    "Packages",
    "Common Files",
    "Package Cache",
    "Installer",
    "Temp",
    "Classes",
    "Policies",
    "WOW6432Node",
    "Programs",
];

pub struct Guard {
    /// Folders many things share: never one of these, nor a folder around it.
    pub shared: Vec<PathBuf>,
    /// Never these either, nor anything inside: Windows, and where people keep their own files.
    pub closed: Vec<PathBuf>,
    /// The apps that are still installed.
    pub entries: Vec<Entry>,
    /// Their names as winget lists them, with Store apps, which Windows' own list doesn't have.
    pub apps: Vec<String>,
}

impl Guard {
    pub fn of_this_pc(entries: Vec<Entry>, apps: Vec<String>) -> Self {
        let shared = [
            FOLDERID_Profile,
            FOLDERID_RoamingAppData,
            FOLDERID_LocalAppData,
            FOLDERID_LocalAppDataLow,
            FOLDERID_UserProgramFiles,
            FOLDERID_ProgramData,
            FOLDERID_ProgramFiles,
            FOLDERID_ProgramFilesX86,
            FOLDERID_StartMenu,
            FOLDERID_Programs,
        ];
        let closed = [
            FOLDERID_Windows,
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Music,
            FOLDERID_Pictures,
            FOLDERID_Videos,
            FOLDERID_SavedGames,
            FOLDERID_Fonts,
            FOLDERID_Public,
            FOLDERID_PublicDesktop,
        ];
        let mut closed: Vec<PathBuf> = closed.iter().filter_map(known_folder).collect();
        closed.extend(synced_folders());
        Self {
            shared: shared.iter().filter_map(known_folder).collect(),
            closed,
            entries,
            apps,
        }
    }

    /// The folder as Windows itself names it, or `None` if it may not be shown.
    pub fn folder(&self, path: &Path) -> Option<PathBuf> {
        let folder = real_folder(path)?;
        let is_around = |known: &PathBuf| is_in(known, &folder);
        let is_closed = self
            .closed
            .iter()
            .any(|closed| is_in(&folder, closed) || is_in(closed, &folder));
        if is_closed || self.shared.iter().any(is_around) || is_shared_name(folder.file_name()?.to_str()?) {
            return None;
        }
        (!self.holds_an_app(&folder)).then_some(folder)
    }

    /// Suites, launchers and game libraries: another app lies in the folder, or the folder lies in another app's.
    fn holds_an_app(&self, folder: &Path) -> bool {
        self.entries.iter().any(|entry| {
            let mut places = folders_named_by(&entry.folder, &[&entry.uninstall, &entry.icon]);
            // Also one that is too close to the drive's root to belong to a single app.
            places.push(with_long_names(PathBuf::from(entry.folder.trim().trim_matches('"'))));
            places.retain(|place| place.is_absolute());
            let is_inside = |place: &PathBuf| is_in(place, folder) || (is_in(folder, place) && !self.is_shared(place));
            places.iter().any(is_inside)
        })
    }

    fn is_shared(&self, place: &Path) -> bool {
        self.shared.iter().any(|known| is_in(known, place))
    }

    /// Whether something named after this app may be shown: not when an installed app goes by that name, or by a longer
    /// one ("Orchard Player Plugins" may use the folder of "Orchard Player").
    pub fn is_name_free(&self, app: &str) -> bool {
        let app = names::app(app).to_lowercase();
        let longer = format!("{app} ");
        let listed = self.entries.iter().map(|entry| entry.name.as_str());
        !listed.chain(self.apps.iter().map(String::as_str)).any(|name| {
            let name = names::app(name).to_lowercase();
            name == app || name.starts_with(&longer)
        })
    }

    /// Whether a folder or key directly in a shared place may have this name: a publisher's never, as its other apps
    /// use it too.
    pub fn is_publisher(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| {
            names::is_same(name, &entry.publisher) || names::is_same(name, names::publisher(&entry.publisher))
        })
    }
}

pub fn is_shared_name(name: &str) -> bool {
    SHARED_NAMES.iter().any(|shared| shared.eq_ignore_ascii_case(name))
}

#[cfg(test)]
pub mod tests {
    use std::fs;
    use std::process::Command;

    use super::*;
    use crate::uninstall::entries::{Place, tests::entry};

    /// A folder for made-up apps, written as Windows names it: `%TEMP%` may hold a short name.
    pub struct Pc {
        _folder: tempfile::TempDir,
        pub root: PathBuf,
    }

    impl Pc {
        pub fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let named = folder.path().canonicalize().unwrap();
            let root = PathBuf::from(named.to_str().unwrap().trim_start_matches(r"\\?\"));
            Self { _folder: folder, root }
        }

        pub fn folder(&self, path: &str) -> PathBuf {
            let folder = self.root.join(path);
            fs::create_dir_all(&folder).unwrap();
            folder
        }

        /// `Data` is shared by all apps, `Documents` holds someone's own files.
        pub fn guard(&self, entries: Vec<Entry>) -> Guard {
            Guard {
                shared: vec![self.folder("Data")],
                closed: vec![self.folder("Documents")],
                entries,
                apps: Vec::new(),
            }
        }
    }

    fn installed(name: &str, publisher: &str, folder: &Path) -> Entry {
        Entry {
            publisher: publisher.into(),
            folder: folder.to_string_lossy().into_owned(),
            uninstall: String::new(),
            ..entry(Place::User, name, name)
        }
    }

    fn link(link: &Path, target: &Path) {
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output();
        assert!(made.unwrap().status.success());
    }

    #[test]
    fn an_apps_own_folder_passes_in_the_spelling_windows_uses() {
        let pc = Pc::new();
        let folder = pc.folder(r"Data\Example Player");
        let guard = pc.guard(Vec::new());
        assert_eq!(guard.folder(&folder), Some(folder.clone()));
        assert_eq!(guard.folder(&pc.root.join(r"data\EXAMPLE player\")), Some(folder));
    }

    #[test]
    fn shared_and_personal_folders_never_pass() {
        let pc = Pc::new();
        let guard = pc.guard(Vec::new());
        assert_eq!(guard.folder(&pc.root.join("Data")), None, "shared by all apps");
        assert_eq!(guard.folder(&pc.root), None, "around it");
        assert_eq!(guard.folder(&pc.root.join("Documents")), None);
        assert_eq!(guard.folder(&pc.folder(r"Documents\Example Player")), None);
        for name in ["Microsoft", "TEMP", "Package Cache", "packages"] {
            assert_eq!(guard.folder(&pc.folder(&format!(r"Data\{name}"))), None, "{name}");
        }
    }

    #[test]
    fn the_real_windows_folders_never_pass() {
        let guard = Guard::of_this_pc(Vec::new(), Vec::new());
        assert!(
            guard.shared.len() >= 9 && guard.closed.len() >= 10,
            "Windows names them all"
        );
        let known = guard.shared.iter().chain(&guard.closed);
        for folder in known.chain(&[PathBuf::from(r"C:\"), PathBuf::from(r"C:\Windows\System32")]) {
            assert_eq!(guard.folder(folder), None, "{}", folder.display());
        }
    }

    #[test]
    fn a_path_that_isnt_written_plainly_never_passes() {
        let pc = Pc::new();
        let folder = pc.folder(r"Data\Example Player");
        let guard = pc.guard(Vec::new());
        let text = folder.to_str().unwrap();
        let odd = [
            format!(r"{text}\..\Example Player"),
            format!("{text}."),
            format!("{text} "),
            format!(r"\\?\{text}"),
            format!(r"\\localhost\{}", text.replace(':', "$")),
            r"Data\Example Player".into(),
            format!(r"{text}\missing"),
            String::new(),
        ];
        for path in odd {
            assert_eq!(guard.folder(Path::new(&path)), None, "{path}");
        }
        fs::write(folder.join("file"), "").unwrap();
        assert_eq!(guard.folder(&folder.join("file")), None, "a file");
    }

    /// Not every drive makes short names; then there is nothing to test.
    #[test]
    fn a_short_name_never_passes() {
        let pc = Pc::new();
        pc.folder(r"Data\Example Player");
        let short = pc.root.join(r"Data\EXAMPL~1");
        if short.is_dir() {
            assert_eq!(pc.guard(Vec::new()).folder(&short), None);
        }
    }

    #[test]
    fn links_never_pass_nor_what_is_reached_through_one() {
        let pc = Pc::new();
        let guard = pc.guard(Vec::new());
        let elsewhere = pc.folder(r"Elsewhere\Inside");
        let junction = pc.root.join(r"Data\Example Player");
        link(&junction, elsewhere.parent().unwrap());
        assert!(junction.join("Inside").is_dir());
        assert_eq!(guard.folder(&junction), None);
        assert_eq!(guard.folder(&junction.join("Inside")), None);
        assert_eq!(guard.folder(&elsewhere), Some(elsewhere));
    }

    #[test]
    fn a_folder_with_another_app_in_or_around_it_never_passes() {
        let pc = Pc::new();
        let launcher = pc.folder(r"Data\Launcher");
        let game = pc.folder(r"Data\Launcher\Games\One");
        let other = installed("Other", "", &game);
        assert_eq!(pc.guard(vec![other]).folder(&launcher), None, "holds a game");
        let library = installed("Launcher", "", &launcher);
        assert_eq!(pc.guard(vec![library]).folder(&game), None, "lies in the launcher");
        let mut by_icon = installed("Other", "", Path::new(""));
        by_icon.icon = format!("{},0", game.join("one.exe").display());
        assert_eq!(
            pc.guard(vec![by_icon]).folder(&launcher),
            None,
            "only its icon says where it is"
        );
        // An app that names a shared folder as its own doesn't close everything in it.
        let odd = installed("Odd", "", &pc.root.join("Data"));
        assert!(pc.guard(vec![odd]).folder(&launcher).is_some());
    }

    #[test]
    fn a_name_another_app_goes_by_is_taken() {
        let pc = Pc::new();
        let mut guard = pc.guard(vec![
            installed("Example Player Plugins 2.0", "Example Software Inc.", Path::new("")),
            installed("Orchard (64-bit)", "Orchard", Path::new("")),
        ]);
        guard.apps = vec!["Store Notes".into()];
        for taken in ["Example Player", "example player 5.2", "Orchard", "Store Notes"] {
            assert!(!guard.is_name_free(taken), "{taken}");
        }
        assert!(guard.is_name_free("Example Editor") && guard.is_name_free("Exam"));
        assert!(guard.is_publisher("Example Software") && guard.is_publisher("example software inc."));
        assert!(!guard.is_publisher("Example"));
    }
}
