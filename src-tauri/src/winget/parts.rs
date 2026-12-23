//! Which installed entries are only parts of other apps. Microsoft Store apps bring shared packages with them, called
//! frameworks ("Microsoft.VCLibs…"); winget lists those too, but Windows Settings doesn't, and neither does WinOrchard.
//! Windows' own hidden entries are left out by winget itself. Windows only; elsewhere nothing counts as a part.

use super::Package;

/// How winget writes the id of a Store package it doesn't know from a catalog.
#[cfg(windows)]
const STORE_PREFIX: &str = r"MSIX\";

/// Where Windows keeps each package's folder, for this account.
#[cfg(windows)]
pub const PACKAGES: &str =
    r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

pub fn without_parts(mut packages: Vec<Package>) -> Vec<Package> {
    packages.retain(|package| !is_part(&package.id));
    packages
}

#[cfg(windows)]
fn is_part(id: &str) -> bool {
    let Some(full_name) = id.strip_prefix(STORE_PREFIX) else {
        return false;
    };
    manifest(full_name).is_some_and(|manifest| is_framework(&manifest))
}

#[cfg(not(windows))]
fn is_part(_id: &str) -> bool {
    false
}

/// `None` when Windows no longer knows the package.
#[cfg(windows)]
fn manifest(full_name: &str) -> Option<String> {
    let package = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(format!(r"{PACKAGES}\{full_name}"))
        .ok()?;
    let folder: String = package.get_value("PackageRootFolder").ok()?;
    std::fs::read_to_string(std::path::Path::new(&folder).join("AppxManifest.xml")).ok()
}

/// A framework says so in its manifest: `<Framework>true</Framework>`.
#[cfg(windows)]
fn is_framework(manifest: &str) -> bool {
    let value = manifest
        .split_once("<Framework>")
        .and_then(|(_, rest)| rest.split_once("</Framework>"));
    value.is_some_and(|(value, _)| matches!(value.trim(), "true" | "1"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_a_manifest_that_says_so_is_a_framework() {
        let manifest = |inside: &str| format!("<Package><Properties>{inside}</Properties></Package>");
        assert!(is_framework(&manifest("<Framework>true</Framework>")));
        assert!(is_framework(&manifest("<Framework> true </Framework>")));
        assert!(!is_framework(&manifest("<Framework>false</Framework>")));
        assert!(!is_framework(&manifest("<DisplayName>Orchard</DisplayName>")));
    }

    #[test]
    fn ordinary_apps_and_unknown_packages_stay_in_the_list() {
        let app = |id: &str| Package {
            name: "App".into(),
            id: id.into(),
            version: "1.0".into(),
            available: None,
            source: String::new(),
        };
        let apps = vec![
            app("7zip.7zip"),
            app(r"ARP\Machine\X64\Orchard"),
            app(r"MSIX\WinOrchard.NoSuchPackage_1.0.0.0_x64__0000000000000"),
        ];
        assert_eq!(without_parts(apps.clone()), apps);
    }
}
