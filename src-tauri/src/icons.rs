//! App icons for the lists. Windows-only: for each app, the icon of the program its uninstall entry names, or of its
//! Start menu entry, or for a Store app the logo in its package, or failing all an icon already saved in the `IconCache` folder of the data folder (the WinUI
//! version of WinOrchard saved the icons it downloaded there; this version only reads them). `icons.ps1` does the
//! finding. Returned as PNGs (base64), keyed by lower-case winget id, and kept in `icon_cache.rs`. The command is in `commands/icons.rs`.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::icon_cache::{self, IconCache};
use crate::{debug, powershell};

const ICON_SCRIPT: &str = include_str!("icons.ps1");

type Icons = BTreeMap<String, String>;

/// The icons found so far, read from disk on first use. A window that opens shows these at once.
static FOUND: Mutex<Option<IconCache>> = Mutex::new(None);

/// `names` maps winget id to app name (the name finds the app in Windows). Apps without an icon are left out.
pub fn find(names: &BTreeMap<String, String>) -> Result<Icons, String> {
    let unknown = with_found(|found| not_known(names, found));
    if !unknown.is_empty() {
        let new = look_up(&unknown)?;
        debug::log(&format!("App icons: {} resolved", new.len()));
        with_found(|found| remember(found, &unknown, new));
    }
    Ok(with_found(|found| only(names, found)))
}

/// After an app was updated or installed: its icon may be a new one.
pub fn forget(id: &str) {
    with_found(|found| {
        if found.remove(id) {
            found.save(&icon_cache::default_file());
        }
    });
}

fn look_up(names: &BTreeMap<String, String>) -> Result<Icons, String> {
    let names = serde_json::to_string(names).map_err(|error| error.to_string())?;
    let json = debug::timed(
        "App icons",
        || powershell::run(ICON_SCRIPT, &[("WINORCHARD_ICON_NAMES", &names)]),
        |_| "read".into(),
    )?;
    by_lowercase_id(&json)
}

fn remember(found: &mut IconCache, asked: &BTreeMap<String, String>, new: Icons) {
    let now = since_1970();
    for id in asked.keys().filter(|id| !new.contains_key(&id.to_lowercase())) {
        found.add_missing(id, now);
    }
    for (id, png) in new {
        found.add(&id, png, now);
    }
    found.save(&icon_cache::default_file());
}

fn with_found<T>(use_it: impl FnOnce(&mut IconCache) -> T) -> T {
    let mut found: MutexGuard<Option<IconCache>> = FOUND.lock().unwrap_or_else(|error| error.into_inner());
    use_it(found.get_or_insert_with(|| IconCache::load(&icon_cache::default_file(), since_1970())))
}

fn since_1970() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

fn not_known(names: &BTreeMap<String, String>, found: &IconCache) -> BTreeMap<String, String> {
    names
        .iter()
        .filter(|(id, _)| !found.is_known(id))
        .map(|(id, name)| (id.clone(), name.clone()))
        .collect()
}

/// The icons of the apps in `names`.
fn only(names: &BTreeMap<String, String>, found: &IconCache) -> Icons {
    names
        .keys()
        .filter_map(|id| found.get(id).map(|icon| (id.to_lowercase(), icon.clone())))
        .collect()
}

/// winget ids are case-insensitive; the window looks icons up by the lower-case id.
fn by_lowercase_id(json: &str) -> Result<Icons, String> {
    let icons: Icons = serde_json::from_str(json).map_err(|error| error.to_string())?;
    Ok(icons.into_iter().map(|(id, icon)| (id.to_lowercase(), icon)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(ids: &[&str]) -> BTreeMap<String, String> {
        ids.iter().map(|id| (id.to_string(), "Name".to_string())).collect()
    }

    #[test]
    fn icons_are_keyed_by_lowercase_id() {
        let icons = by_lowercase_id(r#"{"7zip.7zip":"AAA","OBSProject.OBSStudio":"BBB"}"#).unwrap();
        assert_eq!(icons.get("obsproject.obsstudio").map(String::as_str), Some("BBB"));
    }

    #[test]
    fn the_script_reads_app_names_only_from_its_environment() {
        assert!(ICON_SCRIPT.contains("$env:WINORCHARD_ICON_NAMES"));
    }

    #[test]
    fn only_apps_without_a_known_icon_are_looked_up() {
        let mut known = IconCache::default();
        known.add("7zip.7zip", "AAA".into(), Duration::ZERO);
        known.add("Other.App", "BBB".into(), Duration::ZERO);
        let wanted = names(&["7zip.7zip", "Zoom.Zoom"]);
        assert_eq!(not_known(&wanted, &known), names(&["Zoom.Zoom"]));
        assert_eq!(only(&wanted, &known).len(), 1);
    }

    /// Runs the real script. Windows PowerShell has no uninstall entry, and the same name in every language.
    #[cfg(windows)]
    #[test]
    fn an_app_known_only_to_the_start_menu_gets_a_png() {
        let wanted = r#"{"Test.Shell":"Windows PowerShell","Test.Nothing":"No app has this name"}"#;
        let json = powershell::run(ICON_SCRIPT, &[("WINORCHARD_ICON_NAMES", wanted)]).unwrap();
        let icons = by_lowercase_id(&json).unwrap();
        const PNG_START: &str = "iVBOR";
        assert!(icons["test.shell"].starts_with(PNG_START));
        assert!(!icons.contains_key("test.nothing"));
    }

    /// A made-up package with a small white logo, and a larger one only meant for high contrast.
    #[cfg(windows)]
    #[test]
    fn a_store_packages_own_logo_is_found_and_put_on_a_tile() {
        const MANIFEST: &str = r"<Package><Properties><Logo>Assets\Logo.png</Logo></Properties></Package>";
        const DRAW_AND_READ: &str = r"
            function Save-Square($name, $width, $color) {
                $square = [Drawing.Bitmap]::new($width, $width)
                [Drawing.Graphics]::FromImage($square).Clear($color)
                $square.Save((Join-Path $env:TEST_PACKAGE $name))
            }
            Save-Square 'Assets\Logo.scale-200.png' 100 'White'
            Save-Square 'Assets\Logo.contrast-black_scale-400.png' 200 'Red'
            Save-Square 'Assets\LogoWide.png' 300 'Red'
            $icon = Read-PackageLogo $env:TEST_PACKAGE
            $middle, $edge = $icon.GetPixel(64, 64), $icon.GetPixel(64, 4)
            '{0} {1} {2}' -f $icon.Width, $middle.Name, $edge.Name";
        let package = tempfile::tempdir().unwrap();
        std::fs::create_dir(package.path().join("Assets")).unwrap();
        std::fs::write(package.path().join("AppxManifest.xml"), MANIFEST).unwrap();
        let env = [
            ("WINORCHARD_ICON_NAMES", "{}"),
            ("TEST_PACKAGE", package.path().to_str().unwrap()),
        ];
        let printed = powershell::run(&format!("{ICON_SCRIPT}\n{DRAW_AND_READ}"), &env).unwrap();
        assert_eq!(printed.lines().last(), Some("128 ffffffff ff2c2c2c"));
    }
}
