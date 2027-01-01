//! Puts back what `remove.rs` removed, from the journal. Never replaces what is there now.

use std::path::{Path, PathBuf};

use super::journal::{Journal, Saved, Step};
use super::{Leftover, Problem, recycle_bin, registry, tasks};
use crate::debug;

/// The last one removed first. Returns what is back; what isn't stays in the journal with its problem.
pub fn undo(journal: &mut Journal) -> Vec<Leftover> {
    let mut back = Vec::new();
    for at in (0..journal.steps.len()).rev() {
        // Should WinOrchard stop in the middle, the next Undo knows that this one may be half done.
        let was_done = std::mem::replace(&mut journal.steps[at].done, false);
        if let Err(error) = journal.save() {
            debug::problem(&format!("Undo couldn't be noted: {error}"));
            journal.steps[at].done = was_done;
            break;
        }
        journal.steps[at].done = was_done;
        let result = put_back(&journal.steps[at]);
        match result {
            Ok(()) => back.push(journal.steps.remove(at).item),
            Err(problem) => {
                // It may have come back in part, and that part must not be in the way the next time.
                journal.steps[at].done = was_done && problem != Problem::Refused;
                journal.steps[at].item.problem = Some(problem);
            }
        }
    }
    if let Err(error) = journal.save() {
        debug::problem(&format!("Saving what was put back failed: {error}"));
    }
    back
}

/// Takes back a step that failed on the way.
pub fn undo_last(journal: &mut Journal) {
    // A folder goes as a whole or not at all, so one that is there never went. Looking in the bin could find an older one.
    let never_went = |step: &Step| {
        let place = Path::new(&step.item.place);
        matches!(step.saved, Saved::Files(_)) && place.symlink_metadata().is_ok()
    };
    let last = journal.steps.last();
    if last.is_some_and(|step| never_went(step) || put_back(step).is_ok()) {
        journal.steps.pop();
    }
}

fn put_back(step: &Step) -> Result<(), Problem> {
    let place = step.item.place.as_str();
    match &step.saved {
        Saved::Files(in_bin) => files(Path::new(place), in_bin.as_deref(), step.done, recycle_bin::find),
        Saved::Key(key) => {
            let path = registry::path(place).ok_or(Problem::Refused)?;
            if step.done && registry::has_key(path) {
                return Err(Problem::InTheWay);
            }
            registry::restore_key(path, key).map_err(|_| Problem::Refused)
        }
        Saved::Value(value) => {
            let (key, name) = registry::split_value(place).ok_or(Problem::Refused)?;
            match registry::save_value(key, name) {
                Ok(None) => registry::restore_value(key, value).map_err(|_| Problem::Refused),
                Ok(Some(there)) if there == *value => Ok(()),
                Ok(Some(_)) => Err(Problem::InTheWay),
                Err(_) => Err(Problem::Refused),
            }
        }
        Saved::Task(task) => match tasks::save(place) {
            Ok(there) if there == *task => Ok(()),
            Ok(_) => Err(Problem::InTheWay),
            Err(_) => tasks::restore(place, task).map_err(|error| {
                debug::problem(&format!("A task couldn't be put back: {error}"));
                Problem::Refused
            }),
        },
    }
}

/// `find`: looks in the bin for what came from a place.
fn files(
    place: &Path,
    in_bin: Option<&Path>,
    was_done: bool,
    find: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<(), Problem> {
    let thing = match in_bin {
        // Once this one is gone, another from the same place would be an older one, not what was removed.
        Some(noted) => noted.symlink_metadata().is_ok().then(|| noted.to_path_buf()),
        None => find(place),
    };
    match thing {
        Some(thing) => recycle_bin::take_out(&thing, place),
        // It never went, or is back already.
        None if !was_done && place.symlink_metadata().is_ok() => Ok(()),
        None => Err(Problem::NotInBin),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::guard::tests::Pc;
    use super::super::registry::tests::TestKey;
    use super::super::remove::remove;
    use super::super::tasks::tests::TestTask;
    use super::super::{Kind, Reason};
    use super::*;
    use crate::uninstall::entries::{Place, tests::entry};

    fn data_folder(pc: &Pc) -> PathBuf {
        let folder = pc.folder(r"Data\Example Player");
        fs::write(folder.join("settings.json"), "12345").unwrap();
        folder
    }

    fn item(kind: Kind, place: &str) -> Leftover {
        let reason = match kind {
            Kind::Folder | Kind::RegistryKey => Reason::NamedAfterApp,
            _ => Reason::OpensNothing,
        };
        Leftover {
            program: Some(r"C:\WinOrchard tests\gone.exe".into()),
            ..Leftover::new(kind, place.into(), reason)
        }
    }

    fn journal(pc: &Pc) -> Journal {
        Journal::open(pc.root.join("removed").join("1.json")).unwrap()
    }

    /// What a new start of WinOrchard would read.
    fn after_a_crash(pc: &Pc) -> Journal {
        journal(pc)
    }

    #[test]
    fn every_kind_goes_and_comes_back() {
        let pc = Pc::new();
        let (folder, key, task) = (data_folder(&pc), TestKey::new("undo"), TestTask::new("undo"));
        let shortcut = pc.folder("Start menu").join("Example Player.lnk");
        fs::write(&shortcut, "a shortcut").unwrap();
        let key = key.fill_and_keep();
        let items = vec![
            item(Kind::Folder, folder.to_str().unwrap()),
            item(Kind::RegistryKey, &format!(r"HKEY_CURRENT_USER\{}", key.1)),
            item(Kind::Shortcut, shortcut.to_str().unwrap()),
            item(Kind::Task, &task.0),
        ];
        let mut journal = journal(&pc);
        assert_eq!(remove(items.clone(), &mut journal, &pc.guard(Vec::new())), []);
        let saved_task = tasks::save(&task.0);
        assert!(!folder.exists() && !registry::has_key(&key.1) && !shortcut.exists() && saved_task.is_err());

        let mut journal = after_a_crash(&pc);
        assert_eq!(journal.items(), items);
        assert_eq!(undo(&mut journal).len(), 4);
        assert_eq!(fs::read_to_string(folder.join("settings.json")).unwrap(), "12345");
        assert!(registry::has_key(&key.1) && shortcut.is_file() && tasks::save(&task.0).is_ok());
        assert!(after_a_crash(&pc).steps.is_empty());
    }

    #[test]
    fn what_changed_since_it_was_shown_stays() {
        let pc = Pc::new();
        let guard = pc.guard(Vec::new());
        let folder = data_folder(&pc);
        let refused = |item: Leftover, guard: &_| {
            let mut journal = journal(&pc);
            let stayed = remove(vec![item], &mut journal, guard);
            assert!(folder.join("settings.json").is_file() && journal.steps.is_empty());
            stayed[0].problem
        };
        let place = folder.to_str().unwrap();
        let shown_as = |reason| Leftover::new(Kind::Folder, place.into(), reason);
        assert_eq!(
            refused(shown_as(Reason::Empty), &guard),
            Some(Problem::Changed),
            "has a file"
        );
        // The person's own files may be in it. It has no tick box, and asking for it anyway changes nothing.
        assert_eq!(refused(shown_as(Reason::InstalledHere), &guard), Some(Problem::Changed));
        let mut other = entry(Place::User, "other", "Other");
        other.folder = folder.join("other").to_string_lossy().into_owned();
        let now_shared = pc.guard(vec![other]);
        assert_eq!(
            refused(shown_as(Reason::NamedAfterApp), &now_shared),
            Some(Problem::Changed)
        );
        let shortcut_to_a_file = folder.join("settings.json");
        let odd = item(Kind::Shortcut, shortcut_to_a_file.to_str().unwrap());
        assert_eq!(refused(odd, &guard), Some(Problem::Changed), "no shortcut");
        // A made-up key with a name apps share, as Windows' own has: if the check ever fails, nothing real is lost.
        let key = TestKey::new("shared name");
        let shared = format!(r"{}\Microsoft", key.0);
        let user = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        user.create_subkey(&shared).unwrap();
        let named_like_windows = item(Kind::RegistryKey, &format!(r"HKEY_CURRENT_USER\{shared}"));
        assert_eq!(refused(named_like_windows, &guard), Some(Problem::Changed));
        assert!(registry::has_key(&shared));
        for kind in [Kind::Startup, Kind::AppPath] {
            let elsewhere = item(kind, r"HKEY_CURRENT_USER\Software\Example\Player");
            assert_eq!(refused(elsewhere, &guard), Some(Problem::Changed), "{kind:?}");
        }
    }

    #[test]
    fn undo_replaces_nothing_and_can_be_tried_again() {
        let pc = Pc::new();
        let folder = data_folder(&pc);
        let mut journal = journal(&pc);
        remove(
            vec![item(Kind::Folder, folder.to_str().unwrap())],
            &mut journal,
            &pc.guard(Vec::new()),
        );
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("new.txt"), "").unwrap();
        assert_eq!(undo(&mut journal), []);
        assert_eq!(after_a_crash(&pc).items()[0].problem, Some(Problem::InTheWay));
        assert!(folder.join("new.txt").is_file() && !folder.join("settings.json").exists());

        fs::remove_dir_all(&folder).unwrap();
        let back = undo(&mut after_a_crash(&pc));
        assert_eq!(back.len(), 1);
        assert!(folder.join("settings.json").is_file());
    }

    #[test]
    fn once_the_bin_is_emptied_undo_says_so() {
        let pc = Pc::new();
        let folder = data_folder(&pc);
        let mut journal = journal(&pc);
        remove(
            vec![item(Kind::Folder, folder.to_str().unwrap())],
            &mut journal,
            &pc.guard(Vec::new()),
        );
        let Saved::Files(Some(in_bin)) = &journal.steps[0].saved else {
            panic!("Windows says where it went");
        };
        // Emptying the real bin would take the person's own things: take this one out by hand.
        recycle_bin::take_out(in_bin, &pc.root.join("elsewhere")).unwrap();
        assert_eq!(undo(&mut journal), []);
        assert_eq!(journal.items()[0].problem, Some(Problem::NotInBin));
        fs::create_dir(&folder).unwrap();
        assert_eq!(undo(&mut journal), [], "a new folder isn't the old one");
    }

    /// Windows couldn't move the folder, and the bin still has an older one from the same place.
    #[test]
    fn a_folder_that_didnt_go_isnt_shown_as_removed() {
        let pc = Pc::new();
        let (folder, older) = (data_folder(&pc), pc.folder("older one in the bin"));
        let mut journal = journal(&pc);
        journal.steps.push(Step {
            item: item(Kind::Folder, folder.to_str().unwrap()),
            // Stands in for the older one in the bin.
            saved: Saved::Files(Some(older.clone())),
            done: false,
        });
        undo_last(&mut journal);
        assert!(journal.steps.is_empty());
        assert!(folder.join("settings.json").is_file() && older.is_dir());
    }

    /// Deleted from the bin, while an older one from the same place is still in it.
    #[test]
    fn an_older_folder_from_the_bin_doesnt_come_back_instead() {
        let pc = Pc::new();
        let (place, older) = (pc.root.join(r"Data\Example Player"), pc.folder("older"));
        let find_older = |_: &Path| Some(older.clone());
        let noted = pc.root.join("no longer in the bin");
        assert_eq!(files(&place, Some(&noted), true, find_older), Err(Problem::NotInBin));
        assert!(older.is_dir() && !place.exists());
        assert_eq!(
            files(&place, None, true, find_older),
            Ok(()),
            "where it went wasn't noted"
        );
        assert_eq!(files(&place, Some(&noted), false, find_older), Ok(()), "back already");
    }

    /// The journal as written before the step, with the step not begun, half done and done.
    #[test]
    fn a_stop_in_the_middle_still_leads_to_a_whole_undo() {
        let pc = Pc::new();
        let folder = data_folder(&pc);
        let not_done = |item: Leftover, saved: Saved| {
            let mut journal = journal(&pc);
            journal.steps.push(Step {
                item,
                saved,
                done: false,
            });
            journal.save().unwrap();
            after_a_crash(&pc)
        };
        let folder_step = || not_done(item(Kind::Folder, folder.to_str().unwrap()), Saved::Files(None));
        assert_eq!(undo(&mut folder_step()).len(), 1, "it never went");
        recycle_bin::put_in(&folder).unwrap();
        assert_eq!(undo(&mut folder_step()).len(), 1, "it went, but where wasn't noted");
        assert!(folder.join("settings.json").is_file());

        let (_test, path) = TestKey::new("crash").fill_and_keep();
        let saved = registry::save_key(&path).unwrap();
        registry::delete_key(&format!(r"{path}\Recent")).unwrap();
        let place = format!(r"HKEY_CURRENT_USER\{path}");
        let mut journal = not_done(item(Kind::RegistryKey, &place), Saved::Key(saved.clone()));
        assert_eq!(undo(&mut journal).len(), 1, "half a key");
        assert_eq!(registry::save_key(&path).unwrap(), saved);
    }
}
