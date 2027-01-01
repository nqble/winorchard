//! Windows' list of installed programs (its uninstall entries), read from the registry. It says how a program is
//! uninstalled, where it lies and for whom it was installed. Nothing here changes the registry. Used by `mod.rs`,
//! `in_use.rs` and `per_user.rs`.

use std::path::{Path, PathBuf};

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use crate::in_use::{folders_named_by, is_gone, is_in, program_in};
use crate::leftovers::names;
use crate::per_user;

/// Which of Windows' three lists an entry is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// For everyone, 64-bit.
    Machine64,
    /// For everyone, 32-bit.
    Machine32,
    /// For this account only.
    User,
}

impl Place {
    const ALL: [Place; 3] = [Place::Machine64, Place::Machine32, Place::User];

    fn open(self) -> Option<RegKey> {
        const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
        const LIST_32_BIT: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
        let (root, path) = match self {
            Place::Machine64 => (HKEY_LOCAL_MACHINE, LIST),
            Place::Machine32 => (HKEY_LOCAL_MACHINE, LIST_32_BIT),
            Place::User => (HKEY_CURRENT_USER, LIST),
        };
        RegKey::predef(root).open_subkey(path).ok()
    }

    /// How winget starts the id of an app it knows only from this list; the entry's key follows.
    fn winget_prefix(self) -> &'static str {
        match self {
            Place::Machine64 => r"ARP\Machine\X64\",
            Place::Machine32 => r"ARP\Machine\X86\",
            Place::User => r"ARP\User\X64\",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub place: Place,
    pub key: String,
    pub name: String,
    pub publisher: String,
    pub folder: String,
    pub uninstall: String,
    /// The command that asks nothing and shows no window; many programs have none.
    pub quiet_uninstall: String,
    pub icon: String,
    /// Installed by Windows Installer (an .msi), which can always work without a window.
    pub windows_installer: bool,
    /// Installed for this account only. The list alone doesn't say: every .msi is in the one for everyone.
    pub own_account: bool,
    /// The program asked Windows not to offer uninstalling it.
    pub no_remove: bool,
}

impl Entry {
    pub fn opens_window(&self) -> bool {
        !self.windows_installer && !self.is_portable() && self.quiet_uninstall.is_empty()
    }

    /// Somebody deleted the program's files without uninstalling it: Windows lists it, but nothing can uninstall it.
    pub fn uninstaller_is_gone(&self) -> bool {
        program_in(&self.uninstall).is_some_and(|program| is_gone(&program))
    }

    /// Only administrators may change it, and a new version's .msi may have to be told that it is for everyone.
    pub fn is_msi_for_everyone(&self) -> bool {
        self.windows_installer && !self.own_account
    }

    /// winget put the program there without an installer, and deletes it itself.
    fn is_portable(&self) -> bool {
        self.uninstall.starts_with("winget uninstall ")
    }
}

/// Every entry with a name; the rest are parts of Windows or of other programs.
pub fn all() -> Vec<Entry> {
    let lists = Place::ALL.into_iter().filter_map(|place| Some((place, place.open()?)));
    lists.flat_map(|(place, list)| read_list(place, &list)).collect()
}

fn read_list(place: Place, list: &RegKey) -> Vec<Entry> {
    let keys = list.enum_keys().flatten();
    keys.filter_map(|key| read_entry(place, list, key)).collect()
}

fn read_entry(place: Place, list: &RegKey, key: String) -> Option<Entry> {
    let entry = list.open_subkey(&key).ok()?;
    let text = |name: &str| entry.get_value::<String, _>(name).unwrap_or_default();
    let is_on = |name: &str| entry.get_value::<u32, _>(name).is_ok_and(|value| value == 1);
    let name = text("DisplayName");
    let windows_installer = is_on("WindowsInstaller");
    let own_account = place == Place::User || (windows_installer && is_msi_of_this_account(&key));
    (!name.is_empty()).then(|| Entry {
        place,
        name,
        publisher: text("Publisher"),
        folder: text("InstallLocation"),
        uninstall: text("UninstallString"),
        quiet_uninstall: text("QuietUninstallString"),
        icon: text("DisplayIcon"),
        windows_installer,
        own_account,
        no_remove: is_on("NoRemove"),
        key,
    })
}

/// Windows Installer keeps the products of each account in that account's part of the registry.
fn is_msi_of_this_account(product: &str) -> bool {
    const PRODUCTS: &str = r"Software\Microsoft\Installer\Products";
    let Some(packed) = packed(product) else {
        return false;
    };
    let user = RegKey::predef(HKEY_CURRENT_USER);
    user.open_subkey(format!(r"{PRODUCTS}\{packed}")).is_ok()
}

/// How Windows Installer writes a product code there: without its signs, and with each group's characters turned round.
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

/// The folder of an .msi app's program, which its entry rarely names. Windows Installer keeps the place of every file
/// it installed, for every account, and forgets it with the uninstall: ask before. It looks through all of them, which
/// takes a few seconds, so this is only for the app at hand.
pub fn msi_program_folder(product: &str) -> Option<PathBuf> {
    const INSTALLED: &str = r"Software\Microsoft\Windows\CurrentVersion\Installer\UserData";
    let product = packed(product)?;
    let accounts = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(INSTALLED).ok()?;
    let mut files = Vec::new();
    for account in accounts.enum_keys().flatten() {
        let Ok(parts) = accounts.open_subkey(format!(r"{account}\Components")) else {
            continue;
        };
        for part in parts.enum_keys().flatten() {
            let file = parts
                .open_subkey(part)
                .and_then(|part| part.get_value::<String, _>(&product));
            files.extend(file);
        }
    }
    program_folder(&files)
}

/// Of the folders with a program, the one with most of the app's files in or below it: a helper program may lie
/// elsewhere. Not one of Windows'. Windows Installer writes `C:\?Folder\file` for a file that other apps use too.
fn program_folder(files: &[String]) -> Option<PathBuf> {
    let files: Vec<String> = files.iter().map(|file| file.replacen(r":\?", r":\", 1)).collect();
    let programs = files.iter().filter(|file| file.to_ascii_lowercase().ends_with(".exe"));
    let folders = programs.flat_map(|file| folders_named_by("", &[file]));
    let files_in = |folder: &PathBuf| files.iter().filter(|file| is_in(Path::new(file), folder)).count();
    folders.max_by_key(files_in)
}

/// The entry of an app winget lists. An app outside the catalog has its place and key in the id, a Store app has no
/// entry. For the others only the name is left: `None` unless exactly one entry fits, or one of several fits exactly.
pub fn of_app<'a>(entries: &'a [Entry], id: &str, name: &str) -> Option<&'a Entry> {
    if id.to_ascii_uppercase().starts_with(r"ARP\") {
        return entries.iter().find(|entry| {
            let known = format!("{}{}", entry.place.winget_prefix(), entry.key);
            known.eq_ignore_ascii_case(id)
        });
    }
    // Windows doesn't list Store apps here: whatever has the name is another app.
    if id.to_ascii_uppercase().starts_with(r"MSIX\") {
        return None;
    }
    let fitting = entries.iter().filter(|entry| per_user::is_same_app(&entry.name, name));
    let fitting: Vec<&Entry> = fitting.collect();
    match fitting[..] {
        [] => None,
        [only] => Some(only),
        _ => only_exact(fitting, name),
    }
}

/// Both "Orchard" and "Orchard Plugins" start with "Orchard", one is it.
pub fn only_exact<'a>(entries: impl IntoIterator<Item = &'a Entry>, name: &str) -> Option<&'a Entry> {
    let mut exact = entries
        .into_iter()
        .filter(|entry| names::is_same(names::app(&entry.name), names::app(name)));
    let first = exact.next()?;
    exact.next().is_none().then_some(first)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn entry(place: Place, key: &str, name: &str) -> Entry {
        Entry {
            place,
            key: key.into(),
            name: name.into(),
            publisher: String::new(),
            folder: String::new(),
            uninstall: r"C:\App\uninstall.exe".into(),
            quiet_uninstall: String::new(),
            icon: String::new(),
            windows_installer: false,
            own_account: place == Place::User,
            no_remove: false,
        }
    }

    /// An .msi's entry alone doesn't say that a folder with the app's name is where the app lies.
    #[test]
    fn an_msi_apps_folder_is_the_one_with_most_of_its_files() {
        let files = [
            r"02:\Software\Example\Player",
            r"C:\?Windows\System32\example.exe",
            r"C:\Users\Me\AppData\Roaming\Example Player\settings.json",
            r"C:\Users\Me\AppData\Roaming\Example\updater.exe",
            r"C:\Users\Me\AppData\Local\Programs\Example Player\tools\helper.exe",
            r"C:\Users\Me\AppData\Local\Programs\Example Player\Example Player.exe",
            r"C:\Users\Me\AppData\Local\Programs\Example Player\player.dll",
        ]
        .map(String::from);
        let folder = PathBuf::from(r"C:\Users\Me\AppData\Local\Programs\Example Player");
        assert_eq!(
            program_folder(&files),
            Some(folder),
            "not the updater's, nearer the drive"
        );
        assert_eq!(
            program_folder(&files[..3]),
            None,
            "a key, a part of Windows and a settings file"
        );
        assert_eq!(
            msi_program_folder("{7A1B9F3E-5C2D-4E8A-9B6F-0D3C2E1A4F5B}"),
            None,
            "no such app"
        );
    }

    #[test]
    fn an_app_outside_the_catalog_is_found_by_its_place_and_key() {
        let entries = [
            entry(Place::Machine64, "Orchard", "Orchard"),
            entry(Place::User, "Orchard", "Orchard"),
        ];
        let found = |id| of_app(&entries, id, "Orchard").map(|entry| entry.place);
        assert_eq!(found(r"ARP\User\X64\Orchard"), Some(Place::User));
        assert_eq!(found(r"arp\machine\x64\orchard"), Some(Place::Machine64));
        assert_eq!(found(r"ARP\Machine\X86\Orchard"), None);
    }

    #[test]
    fn a_product_code_is_packed_as_windows_installer_does() {
        let code = "{12345678-9ABC-DEF0-1234-56789ABCDEF0}";
        assert_eq!(packed(code).unwrap(), "87654321CBA90FED21436587A9CBED0F");
        assert_eq!(packed("Orchard"), None);
        assert!(!is_msi_of_this_account(code));
    }

    #[test]
    fn only_an_installer_without_a_silent_command_opens_a_window() {
        let plain = entry(Place::User, "a", "A");
        assert!(plain.opens_window());
        let mut quiet = plain.clone();
        quiet.quiet_uninstall = r"C:\App\uninstall.exe /S".into();
        assert!(!quiet.opens_window());
        let mut portable = plain;
        portable.uninstall = "winget uninstall --product-code A.A_Microsoft.Winget.Source_8wekyb3d8bbwe".into();
        assert!(!portable.opens_window());
    }

    #[test]
    fn an_uninstaller_is_gone_only_when_its_file_is() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Uninstall Orchard.exe");
        std::fs::write(&file, "").unwrap();
        let mut app = entry(Place::Machine64, "a", "Orchard");
        app.uninstall = format!("\"{}\" /allusers", file.display());
        assert!(!app.uninstaller_is_gone());
        std::fs::remove_file(&file).unwrap();
        assert!(app.uninstaller_is_gone());
        for elsewhere in ["MsiExec.exe /X{1234}", "winget uninstall --product-code A", ""] {
            app.uninstall = elsewhere.into();
            assert!(!app.uninstaller_is_gone(), "{elsewhere}");
        }
    }

    #[test]
    fn a_catalog_app_is_found_by_name_only_when_there_is_one() {
        let entries = [
            entry(Place::User, "a", "Orchard Player 5.2 (64-bit)"),
            entry(Place::User, "b", "Orchard Tools"),
            entry(Place::Machine64, "c", "Orchard Tools"),
        ];
        let found = |name| of_app(&entries, "Some.Id", name).map(|entry| entry.key.as_str());
        assert_eq!(found("Orchard Player"), Some("a"));
        assert_eq!(found("Orchard Tools"), None, "two fit");
        assert_eq!(found("Nothing"), None);
    }

    #[test]
    fn a_name_others_start_with_still_finds_its_own_entry() {
        let entries = [
            entry(Place::User, "a", "Orchard 5.2"),
            entry(Place::User, "b", "Orchard Plugins"),
        ];
        assert_eq!(of_app(&entries, "Some.Id", "Orchard"), Some(&entries[0]));
        let twice = [entries[0].clone(), entry(Place::Machine64, "c", "Orchard")];
        assert_eq!(of_app(&twice, "Some.Id", "Orchard"), None, "either may be it");
        let only_others =
            ["Orchard 5.2 Docs", "Orchard 5.2 Tools", "Orchard 4.0"].map(|name| entry(Place::User, name, name));
        assert_eq!(of_app(&only_others, "Some.Id", "Orchard 5.2"), None, "4.0 isn't it");
    }

    #[test]
    fn a_store_app_has_no_entry_even_when_another_starts_with_its_name() {
        let entries = [entry(Place::User, "a", "Orchard Add-in")];
        let id = r"MSIX\Orchard_1.0_x64__8wekyb3d8bbwe";
        assert_eq!(of_app(&entries, id, "Orchard"), None);
    }

    /// On a key of its own under `HKCU\Software`, deleted afterwards.
    #[test]
    fn entries_are_read_as_windows_stores_them() {
        let path = format!(r"Software\WinOrchard tests\{}", std::process::id());
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (list, _) = user.create_subkey(&path).unwrap();
        let (app, _) = list.create_subkey("{1234}").unwrap();
        app.set_value("DisplayName", &"Orchard").unwrap();
        app.set_value("WindowsInstaller", &1u32).unwrap();
        list.create_subkey("Without a name").unwrap();
        let read = read_list(Place::User, &list);
        user.delete_subkey_all(&path).unwrap();
        // Goes only when no other test run uses it.
        let _ = user.delete_subkey(r"Software\WinOrchard tests");
        assert_eq!(read.len(), 1);
        assert_eq!((read[0].key.as_str(), read[0].name.as_str()), ("{1234}", "Orchard"));
        assert!(read[0].windows_installer && !read[0].no_remove && !read[0].opens_window());
    }
}
