//! The lists of what uninstalled apps left behind, kept in `leftovers.json` until the person has dealt with them, also over
//! a restart. The window gets them through `commands/uninstall.rs` and names a row only by its numbers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use super::guard::Guard;
use super::{Kind, LeftBehind, Stayed, find, names, other_apps};
use crate::uninstall::entries;
use crate::winget::Package;
use crate::{app_info, debug, sample};

/// Tauri manages one `Leftovers` for the whole app (see `main.rs`). The lists are read from disk on first use.
#[derive(Default)]
pub struct Leftovers {
    lists: Mutex<Option<Vec<LeftBehind>>>,
}

impl Leftovers {
    /// Replaces what an earlier uninstall of the same app left.
    pub fn add(&self, app: &Package, stayed: Stayed) {
        let mut items = stayed.items;
        for (number, item) in (1..).zip(&mut items) {
            item.number = number;
        }
        self.change(|lists| {
            lists.retain(|list| !is_of(list, &app.id));
            let number = lists.iter().map(|list| list.number).max().unwrap_or_default() + 1;
            lists.push(LeftBehind {
                number,
                app: app.clone(),
                listed_as: stayed.listed_as,
                items,
            });
        });
    }

    /// The app is back, so nothing of it is left over.
    pub fn forget_app(&self, id: &str) {
        self.change(|lists| lists.retain(|list| !is_of(list, id)));
    }

    pub fn forget_samples(&self) {
        self.change(|lists| lists.retain(|list| !sample::is_sample_id(&list.app.id)));
    }

    /// The person keeps everything on this list.
    pub fn keep(&self, number: u32) {
        self.change(|lists| lists.retain(|list| list.number != number));
    }

    /// Every list as it is now: what is gone or in use again since has left it. `samples`: only made-up apps, or none.
    pub fn current(&self, samples: bool) -> Vec<LeftBehind> {
        self.change(|lists| {
            if lists.iter().any(|list| !sample::is_sample_id(&list.app.id)) {
                refresh(lists);
            }
            let shown = |list: &&LeftBehind| sample::is_sample_id(&list.app.id) == samples;
            lists.iter().filter(shown).cloned().collect()
        })
    }

    /// The folder or file to show in File Explorer. `None` for what isn't one, or is gone.
    pub fn path(&self, number: u32, item: u32) -> Option<PathBuf> {
        self.change(|lists| {
            let list = lists.iter().find(|list| list.number == number)?;
            let item = list.items.iter().find(|known| known.number == item)?;
            let is_file = matches!(item.kind, Kind::Folder | Kind::Shortcut) && !sample::is_sample_id(&list.app.id);
            is_file.then(|| PathBuf::from(&item.place)).filter(|path| path.exists())
        })
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Vec<LeftBehind>) -> T) -> T {
        // Nothing here can be left half-changed by a panic, so a poisoned lock is still good.
        let mut lists: MutexGuard<Option<Vec<LeftBehind>>> =
            self.lists.lock().unwrap_or_else(|error| error.into_inner());
        let lists = lists.get_or_insert_with(|| load(&default_file()));
        let before = lists.clone();
        let result = edit(lists);
        if *lists != before {
            save(&default_file(), lists);
        }
        result
    }
}

fn is_of(list: &LeftBehind, id: &str) -> bool {
    list.app.id.eq_ignore_ascii_case(id)
}

fn refresh(lists: &mut Vec<LeftBehind>) {
    let entries = entries::all();
    let is_back = |list: &LeftBehind| {
        let name = names::app(&list.listed_as);
        entries
            .iter()
            .any(|entry| names::is_same(names::app(&entry.name), name))
    };
    lists.retain(|list| sample::is_sample_id(&list.app.id) || !is_back(list));
    for list in lists.iter_mut().filter(|list| !sample::is_sample_id(&list.app.id)) {
        let guard = Guard::of_this_pc(entries.clone(), other_apps(&list.app));
        list.items.retain(|item| find::is_still_there(item, &guard));
    }
}

fn default_file() -> PathBuf {
    app_info::data_dir().join("leftovers.json")
}

fn load(file: &Path) -> Vec<LeftBehind> {
    // Tests would read and write the lists of the WinOrchard installed on the same PC.
    if cfg!(test) && file == default_file() {
        return Vec::new();
    }
    let text = fs::read_to_string(file).ok();
    text.and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Only lists with something on them: "nothing stayed" is news once, not after a restart.
fn save(file: &Path, lists: &[LeftBehind]) {
    if cfg!(test) && file == default_file() {
        return;
    }
    let worth_keeping = |list: &&LeftBehind| !list.items.is_empty() && !sample::is_sample_id(&list.app.id);
    let kept: Vec<&LeftBehind> = lists.iter().filter(worth_keeping).collect();
    let new = file.with_extension("new");
    let written = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))
        .and_then(|_| fs::write(&new, serde_json::to_string(&kept).unwrap_or_default()))
        .and_then(|_| fs::rename(&new, file));
    if let Err(error) = written {
        debug::problem(&format!("Saving what was left behind failed: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Leftover, samples};
    use super::*;

    fn package(id: &str, name: &str) -> Package {
        Package {
            name: name.into(),
            id: id.into(),
            version: "1".into(),
            available: None,
            source: "winget".into(),
        }
    }

    #[test]
    fn a_list_stays_until_it_is_kept_or_the_app_is_back() {
        let leftovers = Leftovers::default();
        let samples = ["Printer", "Viewer", "Music"].map(|id| package(&format!("WinOrchard.Sample.{id}"), id));
        for app in &samples {
            leftovers.add(app, samples::of(app).unwrap());
        }
        let shown = leftovers.current(true);
        assert!(shown[2].items.is_empty(), "looked, and nothing stayed");
        let rows: Vec<u32> = shown[0].items.iter().map(|item| item.number).collect();
        assert_eq!(rows, [1, 2, 3, 4, 5, 6]);
        assert_eq!(leftovers.path(shown[0].number, 1), None, "made up");

        leftovers.keep(shown[0].number);
        leftovers.forget_app("winorchard.sample.viewer");
        assert_eq!(leftovers.current(true).len(), 1);
        leftovers.forget_samples();
        assert!(leftovers.current(true).is_empty());
    }

    #[test]
    fn only_real_lists_with_something_on_them_are_saved() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("leftovers.json");
        let sample = package("WinOrchard.Sample.Printer", "Printer");
        let items = samples::of(&sample).unwrap().items;
        let list = |number, id: &str, items: &[Leftover]| LeftBehind {
            number,
            app: package(id, id),
            listed_as: id.into(),
            items: items.to_vec(),
        };
        let real = list(1, "Example.Player", &items);
        save(
            &file,
            &[real.clone(), list(2, "Example.Empty", &[]), list(3, &sample.id, &items)],
        );
        assert_eq!(load(&file), [real]);
        fs::write(&file, "half a li").unwrap();
        assert_eq!(load(&file), []);
    }
}
