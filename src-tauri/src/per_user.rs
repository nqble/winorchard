//! Which apps are installed for this Windows account only. Windows lists them under HKEY_CURRENT_USER's Uninstall
//! key; updating them as administrator can put them in the wrong account, so batches update them the normal way.
//! Windows only; elsewhere nothing counts as per-user.

#[cfg(windows)]
pub fn is_per_user(name: &str) -> bool {
    matches_any(&installed_names(), name)
}

#[cfg(not(windows))]
pub fn is_per_user(_name: &str) -> bool {
    false
}

/// winget's name for an app is often the start of the name Windows lists ("Zoom" for "Zoom Workplace (64-bit)").
fn matches_any(names: &[String], name: &str) -> bool {
    names.iter().any(|listed| is_same_app(listed, name))
}

/// `listed` is the name in Windows' uninstall entries, `name` winget's.
pub fn is_same_app(listed: &str, name: &str) -> bool {
    let (listed, name) = (listed.to_lowercase(), name.to_lowercase());
    listed == name || listed.starts_with(&format!("{name} "))
}

#[cfg(windows)]
fn installed_names() -> Vec<String> {
    use crate::uninstall::entries::{self, Place};

    let entries = entries::all().into_iter();
    entries
        .filter(|entry| entry.place == Place::User)
        .map(|entry| entry.name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_name_or_a_longer_listed_name_counts() {
        let names = vec!["Zoom Workplace (64-bit)".to_string(), "Discord".to_string()];
        assert!(matches_any(&names, "discord"));
        assert!(matches_any(&names, "Zoom"));
        assert!(!matches_any(&names, "Zoo"));
        assert!(!matches_any(&names, "OBS Studio"));
    }
}
