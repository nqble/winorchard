//! The lists of what uninstalled apps left behind, kept in `leftovers.json` until the person has dealt with them, also over
//! a restart. The window gets them through `commands/uninstall.rs` and names a row only by its numbers.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::{fs, io};

use super::guard::Guard;
use super::journal::{self, Journal};
use super::{
    Kind, LeftBehind, Leftover, Problem, Reason, Stayed, find, names, other_apps, pointers, remove, samples, undo,
};
use crate::uninstall::entries::{self, Entry};
use crate::winget::Package;
use crate::{app_info, debug, sample};

/// Tauri manages one `Leftovers` for the whole app (see `main.rs`). The lists are read from disk on first use.
#[derive(Default)]
pub struct Leftovers {
    lists: Mutex<Option<Vec<LeftBehind>>>,
    /// One removal or Undo at a time. The lists stay free meanwhile: it can take seconds.
    working: Mutex<()>,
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
                removed: Vec::new(),
                journal: None,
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

    /// Removes the ticked rows of a list. Returns the list as it is then: what stayed says why.
    pub fn remove(&self, number: u32, ticked: &[u32]) -> Option<LeftBehind> {
        let _one_at_a_time = self.working.lock().unwrap_or_else(|error| error.into_inner());
        // The journal's name is saved first: after a crash, the list still leads to it.
        let list = self.edit(number, |list| {
            if !sample::is_sample_id(&list.app.id) {
                list.journal.get_or_insert_with(journal::new_name);
            }
            list.clone()
        })?;
        let chosen = chosen(&list, ticked);
        let (stayed, removed) = match &list.journal {
            Some(name) => {
                journal::delete_old(&journal_folder(), &self.journals());
                remove_for_real(&list, name, chosen)
            }
            None => remove_samples(&list, chosen),
        };
        self.edit(number, |list| {
            let is_gone = |item: &Leftover| removed.iter().any(|gone| gone.number == item.number);
            list.items
                .retain(|item| !is_gone(item) && !stayed.iter().any(|other| other.number == item.number));
            list.items.extend(stayed);
            list.items.sort_by_key(|item| item.number);
            list.removed = removed;
            list.clone()
        })
    }

    /// Puts back what was removed from a list. What isn't back stays in `removed` and says why.
    pub fn undo(&self, number: u32) -> Option<LeftBehind> {
        let _one_at_a_time = self.working.lock().unwrap_or_else(|error| error.into_inner());
        let list = self.edit(number, |list| list.clone())?;
        let (back, removed) = match &list.journal {
            Some(name) => undo_for_real(&list, name),
            None => (list.removed, Vec::new()),
        };
        self.edit(number, |list| {
            list.items
                .retain(|item| !back.iter().any(|other| other.number == item.number));
            list.items.extend(back);
            list.items.sort_by_key(|item| item.number);
            // What an earlier Remove couldn't do isn't news any more.
            list.items.iter_mut().for_each(|item| item.problem = None);
            list.removed = removed;
            list.clone()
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

    /// What Undo still needs.
    fn journals(&self) -> Vec<String> {
        self.change(|lists| {
            let names = lists.iter().filter_map(|list| list.journal.clone());
            names.collect()
        })
    }

    fn edit<T>(&self, number: u32, edit: impl FnOnce(&mut LeftBehind) -> T) -> Option<T> {
        self.change(|lists| lists.iter_mut().find(|list| list.number == number).map(edit))
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Vec<LeftBehind>) -> T) -> T {
        // Nothing here can be left half-changed by a panic, so a poisoned lock is still good.
        let mut lists: MutexGuard<Option<Vec<LeftBehind>>> =
            self.lists.lock().unwrap_or_else(|error| error.into_inner());
        change_in(&mut lists, &default_file(), edit)
    }
}

/// `lists`: `None` until they have been read from the file.
fn change_in<T>(lists: &mut Option<Vec<LeftBehind>>, file: &Path, edit: impl FnOnce(&mut Vec<LeftBehind>) -> T) -> T {
    if lists.is_none() {
        match load(file) {
            Ok(found) => *lists = Some(found),
            Err(error) => {
                // Not kept and not saved: writing over the file would lose the way to what Undo needs.
                debug::problem(&format!("Reading what was left behind failed: {error}"));
                return edit(&mut Vec::new());
            }
        }
    }
    let lists = lists.get_or_insert_default();
    let before = lists.clone();
    let result = edit(lists);
    if *lists != before {
        save(file, lists);
    }
    result
}

/// The ticked rows that may be removed, without what came of an earlier try.
fn chosen(list: &LeftBehind, ticked: &[u32]) -> Vec<Leftover> {
    let is_ticked = |item: &&Leftover| ticked.contains(&item.number) && item.reason != Reason::InstalledHere;
    let mut chosen: Vec<Leftover> = list.items.iter().filter(is_ticked).cloned().collect();
    chosen.iter_mut().for_each(|item| item.problem = None);
    chosen
}

/// What stayed, and all that is in the journal now.
fn remove_for_real(list: &LeftBehind, name: &str, chosen: Vec<Leftover>) -> (Vec<Leftover>, Vec<Leftover>) {
    let stays = |item, problem| Leftover {
        problem: Some(problem),
        ..item
    };
    let Some(mut journal) = open_journal(name) else {
        let stayed = chosen.into_iter().map(|item| stays(item, Problem::NoWayBack));
        return (stayed.collect(), list.removed.clone());
    };
    let entries = entries::all();
    let is_back = is_back(list, &entries);
    let guard = Guard::of_this_pc(entries, other_apps(&list.app));
    let ticked = chosen.len();
    // Reading them takes a second or more.
    let now = if chosen.iter().any(pointers::is_pointer) {
        pointers::read_all()
    } else {
        Vec::new()
    };
    let is_taken =
        |item: &Leftover| is_back || is_name_taken(&list.listed_as, item, &guard) || !pointers::is_as_shown(item, &now);
    let (taken, free): (Vec<_>, Vec<_>) = chosen.into_iter().partition(is_taken);
    let mut stayed = remove::remove(free, &mut journal, &guard);
    stayed.extend(taken.into_iter().map(|item| stays(item, Problem::Changed)));
    let problems: Vec<_> = stayed.iter().map(|item| (item.kind, item.problem)).collect();
    let removed = ticked - stayed.len();
    debug::log(&format!(
        "Removed {removed} of {ticked} leftovers; stayed: {problems:?}"
    ));
    (stayed, journal.items())
}

/// What is back, and what the journal still has.
fn undo_for_real(list: &LeftBehind, name: &str) -> (Vec<Leftover>, Vec<Leftover>) {
    let Some(mut journal) = open_journal(name) else {
        return (Vec::new(), list.removed.clone());
    };
    let back = undo::undo(&mut journal);
    debug::log(&format!("Put back {}, not {}", back.len(), journal.steps.len()));
    (back, journal.items())
}

fn open_journal(name: &str) -> Option<Journal> {
    let journal = Journal::open(journal_folder().join(name));
    let report = |error| debug::problem(&format!("Reading what was removed failed: {error}"));
    journal.map_err(report).ok()
}

fn remove_samples(list: &LeftBehind, chosen: Vec<Leftover>) -> (Vec<Leftover>, Vec<Leftover>) {
    let chosen = chosen.into_iter().map(|item| Leftover {
        problem: samples::problem(&item),
        ..item
    });
    let (stayed, gone): (Vec<_>, Vec<_>) = chosen.partition(|item| item.problem.is_some());
    (stayed, [list.removed.clone(), gone].concat())
}

fn is_of(list: &LeftBehind, id: &str) -> bool {
    list.app.id.eq_ignore_ascii_case(id)
}

fn is_back(list: &LeftBehind, entries: &[Entry]) -> bool {
    let name = names::app(&list.listed_as);
    let mut listed = entries.iter();
    listed.any(|entry| names::is_same(names::app(&entry.name), name))
}

/// Another app came that may use what is named after this one.
fn is_name_taken(listed_as: &str, item: &Leftover, guard: &Guard) -> bool {
    item.reason == Reason::NamedAfterApp && !guard.is_name_free(listed_as)
}

fn refresh(lists: &mut Vec<LeftBehind>) {
    let entries = entries::all();
    lists.retain(|list| sample::is_sample_id(&list.app.id) || !is_back(list, &entries));
    for list in lists.iter_mut().filter(|list| !sample::is_sample_id(&list.app.id)) {
        let guard = Guard::of_this_pc(entries.clone(), other_apps(&list.app));
        list.items
            .retain(|item| find::is_still_there(item, &guard) && !is_name_taken(&list.listed_as, item, &guard));
        // The journal knows best: WinOrchard may have stopped before it could note this in the list.
        if let Some(journal) = list.journal.as_deref().and_then(open_journal) {
            list.removed = journal.items();
        }
    }
}

fn journal_folder() -> PathBuf {
    app_info::data_dir().join("removed")
}

fn default_file() -> PathBuf {
    app_info::data_dir().join("leftovers.json")
}

/// None when there is no file, or a damaged one. One that can't be read now is an error: later it may be.
fn load(file: &Path) -> io::Result<Vec<LeftBehind>> {
    // Tests would read and write the lists of the WinOrchard installed on the same PC.
    if cfg!(test) && file == default_file() {
        return Ok(Vec::new());
    }
    match fs::read(file) {
        Ok(text) => Ok(serde_json::from_slice(&text).unwrap_or_default()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Only lists with something on them: "nothing stayed" is news once, not after a restart.
fn save(file: &Path, lists: &[LeftBehind]) {
    if cfg!(test) && file == default_file() {
        return;
    }
    let worth_keeping =
        |list: &&LeftBehind| (!list.items.is_empty() || list.journal.is_some()) && !sample::is_sample_id(&list.app.id);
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
    use std::os::windows::fs::OpenOptionsExt;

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
    fn ticked_rows_go_and_undo_brings_them_back() {
        let leftovers = Leftovers::default();
        let app = package("WinOrchard.Sample.Printer", "Printer");
        leftovers.add(&app, samples::of(&app).unwrap());
        let numbers = |items: &[Leftover]| items.iter().map(|item| item.number).collect::<Vec<_>>();

        let list = leftovers.remove(1, &[1, 3, 99]).unwrap();
        assert_eq!(
            (numbers(&list.items), numbers(&list.removed)),
            (vec![2, 4, 5, 6], vec![1, 3])
        );
        let list = leftovers.remove(1, &[3, 5, 6]).unwrap();
        assert_eq!(
            (numbers(&list.items), numbers(&list.removed)),
            (vec![2, 4, 5], vec![1, 3, 6])
        );
        assert_eq!(list.items[2].problem, Some(Problem::InUse));
        assert_eq!(leftovers.remove(2, &[1]), None, "no such list");

        let list = leftovers.undo(1).unwrap();
        assert_eq!((numbers(&list.items), list.removed.len()), (vec![1, 2, 3, 4, 5, 6], 0));
        assert!(list.items.iter().all(|item| item.problem.is_none()));
    }

    #[test]
    fn a_folder_the_app_was_installed_in_cant_be_removed() {
        let leftovers = Leftovers::default();
        let app = package("WinOrchard.Sample.Viewer", "Viewer");
        leftovers.add(&app, samples::of(&app).unwrap());
        let list = leftovers.remove(1, &[1]).unwrap();
        assert_eq!((list.items.len(), list.removed.len()), (1, 0));
    }

    fn list(number: u32, id: &str, items: &[Leftover]) -> LeftBehind {
        LeftBehind {
            number,
            app: package(id, id),
            listed_as: id.into(),
            items: items.to_vec(),
            removed: Vec::new(),
            journal: None,
        }
    }

    /// The journal keeps a row as it is given: the page would say that Undo couldn't put it back.
    #[test]
    fn a_row_tried_again_forgets_why_it_stayed() {
        let mut item = Leftover::new(Kind::Folder, r"C:\Example".into(), Reason::NamedAfterApp);
        item.problem = Some(Problem::InUse);
        assert_eq!(chosen(&list(1, "Example.Player", &[item]), &[0])[0].problem, None);
    }

    /// The lists lead to what Undo needs: written over, that is lost.
    #[test]
    fn lists_that_cant_be_read_for_a_moment_are_not_written_over() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("leftovers.json");
        let items = samples::of(&package("WinOrchard.Sample.Printer", "Printer"))
            .unwrap()
            .items;
        let known = list(1, "Example.Player", &items);
        save(&file, std::slice::from_ref(&known));
        let mut lists = None;

        const OTHERS_MAY_DELETE_ONLY: u32 = 4;
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(OTHERS_MAY_DELETE_ONLY)
            .open(&file)
            .unwrap();
        change_in(&mut lists, &file, |lists| lists.push(list(2, "Example.Editor", &items)));
        drop(held);
        assert_eq!(change_in(&mut lists, &file, |lists| lists.clone()), [known]);
    }

    #[test]
    fn only_real_lists_with_something_on_them_are_saved() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("leftovers.json");
        let sample = package("WinOrchard.Sample.Printer", "Printer");
        let items = samples::of(&sample).unwrap().items;
        let real = list(1, "Example.Player", &items);
        save(
            &file,
            &[real.clone(), list(2, "Example.Empty", &[]), list(3, &sample.id, &items)],
        );
        assert_eq!(load(&file).unwrap(), [real]);
        fs::write(&file, "half a li").unwrap();
        assert_eq!(load(&file).unwrap(), []);
    }
}
