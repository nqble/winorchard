//! What was removed and how to put it back: one file for each list, in `%LOCALAPPDATA%\WinOrchard\removed`. Every step is
//! written down before it happens, so the file is true even if WinOrchard or the PC stops in the middle.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::Leftover;
use super::registry::{Key, Value};
use super::tasks::Task;

/// About as long as Windows itself keeps things in the Recycle Bin.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// All it takes to put one thing back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Saved {
    /// In the Recycle Bin, and where in it, if that is known.
    Files(Option<PathBuf>),
    Key(Key),
    Value(Value),
    Task(Task),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub item: Leftover,
    pub saved: Saved,
    /// Whether it was carried out to the end. If not, the thing may be there, gone, or (a key) partly gone.
    pub done: bool,
}

pub struct Journal {
    file: PathBuf,
    pub steps: Vec<Step>,
}

impl Journal {
    /// An empty one if there is no such file. One that can't be read is an error: writing over it would lose what it says.
    pub fn open(file: PathBuf) -> io::Result<Self> {
        let steps = match fs::read(&file) {
            Ok(text) => serde_json::from_slice(&text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        Ok(Self { file, steps })
    }

    /// What it can put back.
    pub fn items(&self) -> Vec<Leftover> {
        self.steps.iter().map(|step| step.item.clone()).collect()
    }

    /// Writes it to the disk itself, not only to Windows' memory: what follows can't be taken back without it.
    pub fn save(&self) -> io::Result<()> {
        if self.steps.is_empty() {
            return match fs::remove_file(&self.file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        fs::create_dir_all(self.file.parent().unwrap_or(Path::new(".")))?;
        let new = self.file.with_extension("new");
        let mut file = File::create(&new)?;
        file.write_all(&serde_json::to_vec(&self.steps)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&new, &self.file)
    }
}

/// A name for a new journal that no other one has.
pub fn new_name() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{}.json", now.as_millis())
}

/// The bin has been emptied by then, most likely. `shown`: the journals of the lists that are still there.
pub fn delete_old(folder: &Path, shown: &[String]) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        if shown.iter().any(|name| file.file_name() == name.as_str()) {
            continue;
        }
        let changed = file.metadata().and_then(|found| found.modified());
        let age = changed.ok().and_then(|changed| changed.elapsed().ok());
        if age.is_some_and(|age| age > KEPT) {
            let _ = fs::remove_file(file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, Reason};
    use super::*;

    fn step() -> Step {
        let item = Leftover::new(Kind::Folder, r"C:\Example".into(), Reason::Empty);
        Step {
            item,
            saved: Saved::Files(None),
            done: false,
        }
    }

    #[test]
    fn a_journal_is_read_back_and_goes_when_nothing_is_left_to_undo() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("removed").join(new_name());
        let mut journal = Journal::open(file.clone()).unwrap();
        assert!(journal.steps.is_empty() && journal.save().is_ok());
        journal.steps.push(step());
        journal.save().unwrap();
        assert_eq!(Journal::open(file.clone()).unwrap().steps, [step()]);
        fs::write(&file, "half a jou").unwrap();
        assert!(Journal::open(file.clone()).is_err(), "not taken for an empty one");
        journal.steps.clear();
        journal.save().unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn only_old_journals_no_list_leads_to_are_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let [old, new, old_but_shown] = ["1.json", "2.json", "3.json"].map(|name| folder.path().join(name));
        for file in [&old, &new, &old_but_shown] {
            fs::write(file, "[]").unwrap();
        }
        let long_ago = SystemTime::now() - KEPT - Duration::from_secs(60);
        for file in [&old, &old_but_shown] {
            let file = File::options().write(true).open(file).unwrap();
            file.set_modified(long_ago).unwrap();
        }
        delete_old(folder.path(), &["3.json".into()]);
        assert!(!old.exists() && new.exists());
        assert!(old_but_shown.exists(), "its page still has Undo");
    }
}
