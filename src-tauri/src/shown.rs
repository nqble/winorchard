//! The apps WinOrchard has shown in this session. The queue takes no other: winget only ever runs with ids the person
//! could see, and the window's word for that isn't enough. Filled by `commands/packages.rs`, asked by
//! `commands/queue.rs`. Tauri manages one `Shown` for the whole app (see `main.rs`).

use std::collections::HashSet;
use std::sync::Mutex;

use crate::winget::Package;
use crate::{debug, topgrade};

/// Topgrade itself: the Tools tab offers to install it without any list (`TOPGRADE` in `ui/tools/ToolDetail.tsx`).
const TOPGRADE_ID: &str = "topgrade-rs.topgrade";

#[derive(Default)]
pub struct Shown {
    /// Each app's id in lower case, and its source.
    apps: Mutex<HashSet<(String, String)>>,
}

impl Shown {
    /// For every list of apps on its way to the window.
    pub fn remember(&self, packages: &[Package]) {
        // A panic can't leave the set half-changed, so a poisoned lock is still good.
        let mut apps = self.apps.lock().unwrap_or_else(|error| error.into_inner());
        apps.extend(packages.iter().map(key));
    }

    /// Those of `packages` that were shown. A tool is not looked up here: Topgrade runs only the tools it found itself.
    pub fn only(&self, packages: Vec<Package>) -> Vec<Package> {
        let apps = self.apps.lock().unwrap_or_else(|error| error.into_inner());
        let is_topgrade = |package: &Package| key(package) == (TOPGRADE_ID.to_string(), "winget".to_string());
        let was_shown = |package: &Package| {
            package.source == topgrade::SOURCE || is_topgrade(package) || apps.contains(&key(package))
        };
        let (shown, unknown): (Vec<_>, Vec<_>) = packages.into_iter().partition(was_shown);
        for package in unknown {
            debug::problem(&format!("The window asked for {}, which was never shown", package.id));
        }
        shown
    }
}

/// winget's ids don't tell upper from lower case.
fn key(package: &Package) -> (String, String) {
    (package.id.to_lowercase(), package.source.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(id: &str, source: &str) -> Package {
        Package {
            name: id.into(),
            id: id.into(),
            version: "1".into(),
            available: None,
            source: source.into(),
        }
    }

    #[test]
    fn the_queue_takes_only_apps_that_were_shown() {
        let shown = Shown::default();
        shown.remember(&[package("OBSProject.OBSStudio", "winget")]);
        let asked = vec![
            package("obsproject.obsstudio", "winget"),
            package("Never.Shown", "winget"),
            package("OBSProject.OBSStudio", "msstore"),
            package("scoop", topgrade::SOURCE),
            package(TOPGRADE_ID, "winget"),
        ];
        let taken: Vec<String> = shown.only(asked).into_iter().map(|package| package.id).collect();
        assert_eq!(taken, ["obsproject.obsstudio", "scoop", TOPGRADE_ID]);
    }
}
