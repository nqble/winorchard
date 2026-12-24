//! Which apps are installed for this Windows account only. Windows lists them under HKEY_CURRENT_USER's Uninstall
//! key, except an .msi: that is always in the list for everyone, and only Windows Installer's own keys tell. Updating
//! them as administrator can put them in the wrong account, so batches update them the normal way.
//! Windows only; elsewhere nothing counts as per-user.

#[cfg(windows)]
use winreg::RegKey;
#[cfg(windows)]
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

#[cfg(windows)]
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
#[cfg(windows)]
const UNINSTALL_32_BIT: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
#[cfg(windows)]
const INSTALLER_PRODUCTS: &str = r"Software\Microsoft\Installer\Products";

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
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut names = Vec::new();
    if let Ok(list) = user.open_subkey(UNINSTALL) {
        names.extend(names_in(&list, |_| true));
    }
    // Without this key no .msi was installed for this account only.
    let Ok(products) = user.open_subkey(INSTALLER_PRODUCTS) else {
        return names;
    };
    for path in [UNINSTALL, UNINSTALL_32_BIT] {
        if let Ok(list) = machine.open_subkey(path) {
            names.extend(names_in(&list, |key| is_own_msi(&products, key)));
        }
    }
    names
}

/// The names of the entries in one of Windows' uninstall lists whose key is `wanted`.
#[cfg(windows)]
fn names_in(list: &RegKey, wanted: impl Fn(&str) -> bool) -> Vec<String> {
    let keys = list.enum_keys().flatten().filter(|key| wanted(key));
    keys.filter_map(|key| list.open_subkey(key).ok()?.get_value("DisplayName").ok())
        .collect()
}

/// `products` is where Windows Installer keeps this account's own products.
#[cfg(windows)]
fn is_own_msi(products: &RegKey, key: &str) -> bool {
    packed(key).is_some_and(|product| products.open_subkey(product).is_ok())
}

/// How Windows Installer writes a product code there: without its signs, and with each group's characters turned round.
/// `None` when the key isn't a product code.
#[cfg(windows)]
fn packed(product: &str) -> Option<String> {
    const GROUPS: [usize; 11] = [8, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2];
    let plain: Vec<char> = product.chars().filter(char::is_ascii_hexdigit).collect();
    if plain.len() != GROUPS.iter().sum::<usize>() {
        return None;
    }
    let mut rest = plain.as_slice();
    let mut packed = String::new();
    for size in GROUPS {
        let (group, after) = rest.split_at(size);
        packed.extend(group.iter().rev());
        rest = after;
    }
    Some(packed)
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

    /// On a key of its own under `HKCU\Software`, deleted afterwards.
    #[cfg(windows)]
    #[test]
    fn an_msi_for_this_account_is_told_from_one_for_everyone() {
        const OWN: &str = "{12345678-9ABC-DEF0-1234-56789ABCDEF0}";
        const EVERYONES: &str = "{00000000-9ABC-DEF0-1234-56789ABCDEF0}";
        let path = format!(r"Software\WinOrchard per-user test {}", std::process::id());
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (list, _) = user.create_subkey(format!(r"{path}\Uninstall")).unwrap();
        for (key, name) in [(OWN, "Own"), (EVERYONES, "Everyone's"), ("Orchard", "Not an .msi")] {
            let (entry, _) = list.create_subkey(key).unwrap();
            entry.set_value("DisplayName", &name).unwrap();
        }
        let (products, _) = user.create_subkey(format!(r"{path}\Products")).unwrap();
        products.create_subkey("87654321CBA90FED21436587A9CBED0F").unwrap();
        let names = names_in(&list, |key| is_own_msi(&products, key));
        user.delete_subkey_all(&path).unwrap();
        assert_eq!(names, ["Own"]);
    }
}
