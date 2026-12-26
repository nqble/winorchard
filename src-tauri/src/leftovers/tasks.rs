//! Saves, deletes and restores a scheduled task of this account, through Windows' own task service (`tasks.ps1`).

use serde::{Deserialize, Serialize};

use crate::powershell;

const SCRIPT: &str = include_str!("tasks.ps1");
/// It goes back to Windows in an environment variable, which can't be longer than 32,767 letters.
const MOST_LETTERS: usize = 30_000;

/// All of a task, as Windows exports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    xml: String,
    /// How it signs in: Windows' number.
    logon: i32,
}

/// An error also when the task couldn't be restored later.
pub fn save(task: &str) -> Result<Task, String> {
    let saved: Task = serde_json::from_str(run("save", task, &[])?.trim()).map_err(|error| error.to_string())?;
    if saved.xml.chars().count() > MOST_LETTERS {
        return Err("too long to be restored".into());
    }
    Ok(saved)
}

pub fn delete(task: &str) -> Result<(), String> {
    run("delete", task, &[]).map(drop)
}

pub fn restore(task: &str, saved: &Task) -> Result<(), String> {
    let logon = saved.logon.to_string();
    let how = [("WINORCHARD_XML", saved.xml.as_str()), ("WINORCHARD_LOGON", &logon)];
    run("restore", task, &how).map(drop)
}

fn run(what: &str, task: &str, more: &[(&str, &str)]) -> Result<String, String> {
    let mut values = vec![("WINORCHARD_DO", what), ("WINORCHARD_TASK", task)];
    values.extend(more);
    powershell::run(SCRIPT, &values)
}

/// With a real task that is switched off, starts nothing, and is deleted afterwards.
#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct TestTask(pub String);

    impl TestTask {
        pub fn new(name: &str) -> Self {
            let task = Self(format!(r"\WinOrchard tests {name} é {}", std::process::id()));
            let xml = r#"<?xml version="1.0" encoding="UTF-16"?>
                <Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
                <Triggers><TimeTrigger><StartBoundary>2030-01-01T08:00:00</StartBoundary></TimeTrigger></Triggers>
                <Settings><Enabled>false</Enabled></Settings>
                <Actions><Exec><Command>C:\WinOrchard tests\gone.exe</Command></Exec></Actions></Task>"#;
            let as_the_person_signed_in = 3;
            let made = Task {
                xml: xml.into(),
                logon: as_the_person_signed_in,
            };
            restore(&task.0, &made).unwrap();
            task
        }
    }

    impl Drop for TestTask {
        fn drop(&mut self) {
            let _ = delete(&self.0);
        }
    }

    #[test]
    fn a_task_goes_and_comes_back_the_same() {
        let task = TestTask::new("task");
        let saved = save(&task.0).unwrap();
        assert!(saved.xml.contains("gone.exe"));
        assert!(restore(&task.0, &saved).is_err(), "never replaces one that is there");
        delete(&task.0).unwrap();
        assert!(save(&task.0).is_err(), "gone");
        restore(&task.0, &saved).unwrap();
        assert_eq!(save(&task.0).unwrap(), saved);
        assert!(
            save(&format!("{} (WinOrchard test)", task.0)).is_err(),
            "the copy is gone"
        );
    }
}
