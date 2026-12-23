//! Lists kept between runs in the data folder: the last list of updates (`updates-cache.json`), which the window shows
//! the moment it opens while winget checks again (about 5 seconds), and every installed app (`installed-cache.json`),
//! which the Installed tab lists and Discover uses to mark search results that are already installed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::Package;
use crate::{app_info, debug};

pub fn default_file() -> PathBuf {
    app_info::data_dir().join("updates-cache.json")
}

/// Every installed app as of the last check, with `available` set for those that have an update.
pub fn installed_file() -> PathBuf {
    app_info::data_dir().join("installed-cache.json")
}

/// Adds an app installed from Discover, so it reads "Installed" before the next full check.
pub fn remember_installed(file: &Path, package: &Package) {
    let mut installed = load(file);
    installed.retain(|known| !known.id.eq_ignore_ascii_case(&package.id));
    installed.push(Package {
        available: None,
        ..package.clone()
    });
    save(file, &installed);
}

/// An app that was just updated leaves the list of updates, and its new version is the installed one.
pub fn remember_updated(updates: &Path, installed: &Path, package: &Package) {
    let is_it = |known: &Package| known.id.eq_ignore_ascii_case(&package.id);
    let mut waiting = load(updates);
    waiting.retain(|known| !is_it(known));
    save(updates, &waiting);
    let mut all = load(installed);
    for known in all.iter_mut().filter(|known| is_it(known)) {
        if let Some(version) = known.available.take() {
            known.version = version;
        }
    }
    save(installed, &all);
}

/// An app that was uninstalled leaves both lists.
pub fn remember_uninstalled(updates: &Path, installed: &Path, package: &Package) {
    for file in [updates, installed] {
        let mut known = load(file);
        known.retain(|app| !app.id.eq_ignore_ascii_case(&package.id));
        save(file, &known);
    }
}

/// Written beside the file first and then put in its place: the window may read the list at any moment, and half a list
/// reads as an empty one.
pub fn save(file: &Path, packages: &[Package]) {
    static SAVING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
    let new = file.with_extension("new");
    let written = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))
        .and_then(|_| fs::write(&new, serde_json::to_string(packages).unwrap_or_default()))
        .and_then(|_| fs::rename(&new, file));
    if let Err(error) = written {
        debug::problem(&format!("Saving the updates cache failed: {error}"));
    }
}

/// Empty when there's no cache yet or it can't be read.
pub fn load(file: &Path) -> Vec<Package> {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_read_while_it_is_saved_is_whole() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("installed-cache.json");
        let app = Package {
            name: "OBS Studio".into(),
            id: "OBSProject.OBSStudio".into(),
            version: "33.0.1".into(),
            available: None,
            source: "winget".into(),
        };
        let list = vec![app; 300];
        save(&file, &list);
        std::thread::scope(|scope| {
            let saving = scope.spawn(|| (0..200).for_each(|_| save(&file, &list)));
            while !saving.is_finished() {
                assert_eq!(load(&file).len(), list.len());
            }
        });
    }

    #[test]
    fn a_saved_list_comes_back_and_a_missing_one_is_empty() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("updates-cache.json");
        assert!(load(&file).is_empty());
        let list = vec![Package {
            name: "OBS Studio".into(),
            id: "OBSProject.OBSStudio".into(),
            version: "33.0.1".into(),
            available: Some("33.0.3".into()),
            source: "winget".into(),
        }];
        save(&file, &list);
        assert_eq!(load(&file), list);
    }

    #[test]
    fn an_updated_app_is_no_update_any_more() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, installed) = (folder.path().join("updates.json"), folder.path().join("installed.json"));
        let app = |id: &str| Package {
            name: id.into(),
            id: id.into(),
            version: "1".into(),
            available: Some("2".into()),
            source: "winget".into(),
        };
        save(&updates, &[app("A.A"), app("B.B")]);
        save(&installed, &[app("A.A"), app("B.B")]);
        remember_updated(&updates, &installed, &app("a.a"));
        assert_eq!(load(&updates), [app("B.B")]);
        let known = load(&installed);
        assert_eq!((known[0].version.as_str(), &known[0].available), ("2", &None));
        assert_eq!(known[1], app("B.B"));
    }

    #[test]
    fn an_uninstalled_app_leaves_both_lists() {
        let folder = tempfile::tempdir().unwrap();
        let (updates, installed) = (folder.path().join("updates.json"), folder.path().join("installed.json"));
        let app = |id: &str| Package {
            name: id.into(),
            id: id.into(),
            version: "1".into(),
            available: Some("2".into()),
            source: "winget".into(),
        };
        save(&updates, &[app("A.A")]);
        save(&installed, &[app("A.A"), app("B.B")]);
        remember_uninstalled(&updates, &installed, &app("a.a"));
        assert!(load(&updates).is_empty());
        assert_eq!(load(&installed), [app("B.B")]);
    }

    #[test]
    fn an_installed_app_is_remembered_once_without_an_update() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("installed-cache.json");
        let seven_zip = Package {
            name: "7-Zip".into(),
            id: "7zip.7zip".into(),
            version: "26.06".into(),
            available: Some("26.07".into()),
            source: "winget".into(),
        };
        remember_installed(&file, &seven_zip);
        remember_installed(&file, &seven_zip);
        let installed = load(&file);
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].available, None);
    }
}
