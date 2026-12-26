//! Removes leftovers the person ticked. Each one is looked at again, then saved in the journal, and only then removed:
//! what can't be saved stays. `undo.rs` puts them back.

use std::path::{Path, PathBuf};

use super::folders::{is_link, may_delete};
use super::guard::Guard;
use super::journal::{Journal, Saved, Step};
use super::{Kind, Leftover, Problem, Reason, find, recycle_bin, registry, tasks, undo};
use crate::debug;
use crate::in_use;

/// Removes them one after another. Returns those that stayed, each with its problem.
pub fn remove(items: Vec<Leftover>, journal: &mut Journal, guard: &Guard) -> Vec<Leftover> {
    let mut stayed = Vec::new();
    for mut item in items {
        item.problem = remove_one(&item, journal, guard).err();
        if item.problem.is_some() {
            stayed.push(item);
        }
    }
    stayed
}

fn remove_one(item: &Leftover, journal: &mut Journal, guard: &Guard) -> Result<(), Problem> {
    if !may_go(item, guard) {
        return Err(Problem::Changed);
    }
    let is_folder = item.kind == Kind::Folder;
    if is_folder && !in_use::programs_with_files_in(&[PathBuf::from(&item.place)]).is_empty() {
        return Err(Problem::InUse);
    }
    let step = Step {
        item: item.clone(),
        saved: save(item)?,
        done: false,
    };
    journal.steps.push(step);
    if journal.save().is_err() {
        journal.steps.pop();
        return Err(Problem::NoWayBack);
    }
    let result = take_away(journal);
    if result.is_err() {
        // A key may be half gone. If it can't be made whole now, its step stays for Undo.
        undo::undo_last(journal);
    }
    if let Err(error) = journal.save() {
        // The step was written before, as not done: Undo then finds out for itself how far it got.
        debug::problem(&format!("Saving what was removed failed: {error}"));
    }
    result
}

/// Whether it is still what was shown, and something WinOrchard may remove at all.
pub fn may_go(item: &Leftover, guard: &Guard) -> bool {
    let place = Path::new(&item.place);
    let is_ours = match item.kind {
        Kind::Folder => may_delete(place),
        Kind::RegistryKey => registry::own_key(&item.place).is_some(),
        Kind::Shortcut => {
            let is_shortcut = place.extension().is_some_and(|end| end.eq_ignore_ascii_case("lnk"));
            is_shortcut && !is_link(place) && may_delete(place)
        }
        Kind::Startup | Kind::AppPath | Kind::Task => true,
    };
    item.reason != Reason::InstalledHere && is_ours && find::is_still_there(item, guard)
}

fn save(item: &Leftover) -> Result<Saved, Problem> {
    let saved = match item.kind {
        Kind::Folder | Kind::Shortcut => Some(Saved::Files(None)),
        Kind::RegistryKey | Kind::AppPath => {
            let key = registry::path(&item.place).and_then(|path| registry::save_key(path).ok());
            key.map(Saved::Key)
        }
        Kind::Startup => {
            let value = registry::split_value(&item.place);
            let value = value.and_then(|(key, name)| registry::save_value(key, name).ok().flatten());
            value.map(Saved::Value)
        }
        Kind::Task => match tasks::save(&item.place) {
            Ok(task) => Some(Saved::Task(task)),
            Err(error) => {
                debug::log(&format!("A task couldn't be put back, so it stays: {error}"));
                None
            }
        },
    };
    saved.ok_or(Problem::NoWayBack)
}

/// Carries out the journal's last step.
fn take_away(journal: &mut Journal) -> Result<(), Problem> {
    let Some(step) = journal.steps.last_mut() else {
        return Ok(());
    };
    let place = step.item.place.as_str();
    let refused = |_| Problem::Refused;
    match &mut step.saved {
        Saved::Files(in_bin) => *in_bin = recycle_bin::put_in(Path::new(place))?,
        Saved::Key(_) => registry::delete_key(registry::path(place).ok_or(Problem::Refused)?).map_err(refused)?,
        Saved::Value(_) => {
            let (key, name) = registry::split_value(place).ok_or(Problem::Refused)?;
            registry::delete_value(key, name).map_err(refused)?;
        }
        Saved::Task(_) => tasks::delete(place).map_err(|_| Problem::Refused)?,
    }
    step.done = true;
    Ok(())
}
