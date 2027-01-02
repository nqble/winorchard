//! App icons kept on disk (`icons-cache.json` in the data folder), so finding them again doesn't cost a PowerShell run
//! at every start. `icons.rs` fills and reads it. An icon is looked up again after WinOrchard updated its app, after
//! `MAX_AGE` (the app may have updated itself), and when `icons.ps1` changed (it may draw icons differently). Apps
//! Windows has no icon for are kept too: with even one of them in a list, every list would wait for PowerShell.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{app_info, debug, icons};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_AGE: Duration = DAY.saturating_mul(30);
const MAX_AGE_MISSING: Duration = DAY;

pub fn default_file() -> PathBuf {
    app_info::data_dir().join("icons-cache.json")
}

#[derive(Default, Serialize, Deserialize)]
pub struct IconCache {
    /// Which `icons.ps1` found the icons (`script_mark`). Not WinOrchard's version: few updates change the script, and
    /// finding every icon again takes up to 15 seconds.
    script: u64,
    /// By lower-case winget id.
    icons: BTreeMap<String, SavedIcon>,
    /// Lower-case winget ids of apps without an icon, and when that was found, since 1970.
    #[serde(default)]
    missing: BTreeMap<String, Duration>,
}

#[derive(Serialize, Deserialize)]
struct SavedIcon {
    /// Base64.
    png: String,
    /// When it was found, since 1970.
    found: Duration,
}

fn script_mark() -> u64 {
    let mut hasher = DefaultHasher::new();
    icons::ICON_SCRIPT.hash(&mut hasher);
    hasher.finish()
}

impl IconCache {
    /// `now` is the time since 1970. Empty when there's no file yet, or it can't be read or used any more.
    pub fn load(file: &Path, now: Duration) -> Self {
        let mut cache: Self = fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if cache.script != script_mark() {
            cache.icons.clear();
            cache.missing.clear();
        }
        // A date in the future comes from a clock that was wrong: its age can't be told.
        let is_fresh = |found: Duration, longest| now.checked_sub(found).is_some_and(|age| age < longest);
        cache.icons.retain(|_, icon| is_fresh(icon.found, MAX_AGE));
        cache.missing.retain(|_, found| is_fresh(*found, MAX_AGE_MISSING));
        cache
    }

    pub fn save(&mut self, file: &Path) {
        self.script = script_mark();
        let written = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))
            .and_then(|_| fs::write(file, serde_json::to_string(self).unwrap_or_default()));
        if let Err(error) = written {
            debug::problem(&format!("Saving the icons failed: {error}"));
        }
    }

    pub fn get(&self, id: &str) -> Option<&String> {
        self.icons.get(&id.to_lowercase()).map(|icon| &icon.png)
    }

    /// Whether there is nothing to look up: its icon was found, or Windows has none.
    pub fn is_known(&self, id: &str) -> bool {
        self.get(id).is_some() || self.missing.contains_key(&id.to_lowercase())
    }

    pub fn add_missing(&mut self, id: &str, now: Duration) {
        self.missing.insert(id.to_lowercase(), now);
    }

    pub fn add(&mut self, id: &str, png: String, now: Duration) {
        self.icons.insert(id.to_lowercase(), SavedIcon { png, found: now });
    }

    /// Returns whether anything was known.
    pub fn remove(&mut self, id: &str) -> bool {
        let id = id.to_lowercase();
        let had_none = self.missing.remove(&id).is_some();
        self.icons.remove(&id).is_some() || had_none
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::from_secs(1_800_000_000);

    fn saved(folder: &Path) -> PathBuf {
        let file = folder.join("icons-cache.json");
        let mut cache = IconCache::default();
        cache.add("OBSProject.OBSStudio", "AAA".into(), NOW);
        cache.save(&file);
        file
    }

    #[test]
    fn icons_come_back_after_a_restart_until_they_are_old() {
        let folder = tempfile::tempdir().unwrap();
        let file = saved(folder.path());
        let icon_at = |now| IconCache::load(&file, now).get("obsproject.OBSStudio").cloned();
        assert_eq!(icon_at(NOW + MAX_AGE / 2).as_deref(), Some("AAA"));
        assert_eq!(icon_at(NOW + MAX_AGE), None);
        assert_eq!(icon_at(NOW - Duration::from_secs(1)), None);
    }

    #[test]
    fn icons_of_another_script_are_not_used() {
        let folder = tempfile::tempdir().unwrap();
        let file = saved(folder.path());
        let mut other: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        other["script"] = 1.into();
        fs::write(&file, other.to_string()).unwrap();
        assert_eq!(IconCache::load(&file, NOW).get("OBSProject.OBSStudio"), None);
    }

    #[test]
    fn a_new_winorchard_keeps_the_icons() {
        let folder = tempfile::tempdir().unwrap();
        let text = fs::read_to_string(saved(folder.path())).unwrap();
        assert!(!text.contains(app_info::VERSION), "{text}");
    }

    #[test]
    fn a_missing_or_broken_file_is_an_empty_cache() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("icons-cache.json");
        assert!(IconCache::load(&file, NOW).icons.is_empty());
        fs::write(&file, "{ broken").unwrap();
        assert!(IconCache::load(&file, NOW).icons.is_empty());
    }

    #[test]
    fn an_app_without_an_icon_is_looked_up_again_after_a_day() {
        let folder = tempfile::tempdir().unwrap();
        let file = saved(folder.path());
        let mut cache = IconCache::load(&file, NOW);
        cache.add_missing("Orchard.Plain", NOW);
        cache.save(&file);
        let is_known = |now| IconCache::load(&file, now).is_known("orchard.plain");
        assert!(is_known(NOW + MAX_AGE_MISSING / 2));
        assert!(!is_known(NOW + MAX_AGE_MISSING));
        assert!(cache.remove("Orchard.Plain"));
        assert!(!cache.is_known("Orchard.Plain"));
    }

    #[test]
    fn an_updated_apps_icon_is_forgotten() {
        let mut cache = IconCache::default();
        cache.add("7zip.7zip", "AAA".into(), NOW);
        assert!(cache.remove("7Zip.7Zip"));
        assert!(!cache.remove("7zip.7zip"));
        assert_eq!(cache.get("7zip.7zip"), None);
    }
}
