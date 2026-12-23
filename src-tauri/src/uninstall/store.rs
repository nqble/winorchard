//! Whether a Store package (MSIX) is still there, asked of Windows. Such an app has no uninstall entry, and winget's
//! background service goes on listing it after it was removed, for as long as that service runs. Used by `mod.rs`, and by
//! `winget/mod.rs` to keep removed apps out of the lists.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::winget::{Package, parts};

/// Lowercase winget id → the package that was removed, since WinOrchard started.
static REMOVED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// The packages of this account, without their versions: an update in the background must not look like a removal.
pub fn families() -> BTreeSet<String> {
    let packages = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(parts::PACKAGES);
    let Ok(packages) = packages else {
        return BTreeSet::new();
    };
    packages.enum_keys().flatten().map(|name| family(&name)).collect()
}

/// `Name_1.0_x64__publisher` → `Name_publisher`.
fn family(full_name: &str) -> String {
    let name = full_name.split('_').next().unwrap_or_default();
    let publisher = full_name.rsplit('_').next().unwrap_or_default();
    format!("{name}_{publisher}")
}

/// Whether a package has gone since `before`; if so, `id` stays out of the lists until the package is back.
pub fn is_removed(id: &str, before: &BTreeSet<String>) -> bool {
    let now = families();
    let Some(gone) = before.difference(&now).next() else {
        return false;
    };
    let mut removed = removed();
    removed.get_or_insert_default().insert(id.to_lowercase(), gone.clone());
    true
}

pub fn without_removed(packages: Vec<Package>) -> Vec<Package> {
    match removed().as_ref() {
        Some(removed) => still_there(packages, removed, &families()),
        None => packages,
    }
}

fn still_there(mut packages: Vec<Package>, removed: &HashMap<String, String>, now: &BTreeSet<String>) -> Vec<Package> {
    let is_there = |id: &str| {
        removed
            .get(&id.to_lowercase())
            .is_none_or(|family| now.contains(family))
    };
    packages.retain(|package| is_there(&package.id));
    packages
}

fn removed() -> MutexGuard<'static, Option<HashMap<String, String>>> {
    REMOVED.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_version_is_the_same_family() {
        let old = family("Orchard.Zip_1.0.0.0_x64__abc123");
        assert_eq!(old, "Orchard.Zip_abc123");
        assert_eq!(family("Orchard.Zip_2.0.0.0_neutral_split.language-de_abc123"), old);
        assert_ne!(family("Orchard.Zip_1.0.0.0_x64__other"), old);
    }

    #[test]
    fn a_removed_app_stays_out_of_the_lists_until_it_is_back() {
        let app = |id: &str| Package {
            name: id.into(),
            id: id.into(),
            version: "1".into(),
            available: None,
            source: "winget".into(),
        };
        let removed = HashMap::from([("orchard.zip".to_string(), "Orchard.Zip_abc123".to_string())]);
        let listed = vec![app("Orchard.Zip"), app("Orchard.Paint")];
        let gone = still_there(listed.clone(), &removed, &BTreeSet::new());
        assert_eq!(gone, [app("Orchard.Paint")]);
        let back = BTreeSet::from(["Orchard.Zip_abc123".to_string()]);
        assert_eq!(still_there(listed.clone(), &removed, &back), listed);
    }
}
