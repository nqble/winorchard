//! What Windows says about folders: where its own ones lie, which are synced, whether a path is a plain folder and not a
//! link, and whether this account may delete it. Used by `guard.rs`, which decides.

use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, OPEN_EXISTING,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
use windows_sys::core::GUID;
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

use crate::in_use::is_in;

/// Windows' number for a drive built into the PC, not a network or removable one.
const DRIVE_FIXED: u32 = 3;

/// Exists on a drive in this PC, is no link and isn't reached through one, and is written the way Windows does: no
/// short name (`PROGRA~1`), no `..`.
pub fn real_folder(path: &Path) -> Option<PathBuf> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    if !matches!(prefix.kind(), Prefix::Disk(_)) || !path.is_absolute() || !is_on_fixed_drive(path) {
        return None;
    }
    if !fs::symlink_metadata(path).ok()?.is_dir() || path.ancestors().any(is_link) {
        return None;
    }
    let named_by_windows = fs::canonicalize(path).ok()?;
    let folder = PathBuf::from(named_by_windows.to_str()?.strip_prefix(r"\\?\")?);
    let is_as_written = is_in(&folder, path) && is_in(path, &folder);
    (is_as_written && folder.parent().is_some()).then_some(folder)
}

/// A link, or a folder whose files lie elsewhere (as with OneDrive).
pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

fn is_on_fixed_drive(path: &Path) -> bool {
    let Some(root) = path.ancestors().last() else {
        return false;
    };
    // SAFETY: the text ends with a zero and outlives the call.
    unsafe { GetDriveTypeW(wide(root).as_ptr()) == DRIVE_FIXED }
}

/// Whether this account may delete it without administrator rights. Only asks for the right; nothing is deleted.
pub fn may_delete(path: &Path) -> bool {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let how = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    // SAFETY: the text ends with a zero and outlives the call; the handle is closed at once.
    unsafe {
        let file = CreateFileW(
            wide(path).as_ptr(),
            DELETE,
            share,
            std::ptr::null(),
            OPEN_EXISTING,
            how,
            std::ptr::null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return false;
        }
        CloseHandle(file);
    }
    true
}

/// The path as Windows wants it: UTF-16, with a zero at the end.
pub fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Where Windows keeps one of its folders on this PC; people can move most of them.
pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut path: *mut u16 = std::ptr::null_mut();
    // SAFETY: on success Windows hands over a text that ends with a zero; it is copied, then given back either way.
    unsafe {
        let result = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut path);
        let found = (result == 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|at| *path.add(*at) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(path, length)))
        });
        CoTaskMemFree(path as *const c_void);
        found
    }
}

/// OneDrive, Dropbox and others tell Windows which folders they keep the same on several PCs.
pub fn synced_folders() -> Vec<PathBuf> {
    const SYNCED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";
    let mut found: Vec<PathBuf> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
        .collect();
    let Ok(list) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(SYNCED) else {
        return found;
    };
    for service in list.enum_keys().flatten() {
        let Ok(folders) = list.open_subkey(format!(r"{service}\UserSyncRoots")) else {
            continue;
        };
        let names = folders.enum_values().flatten().map(|(name, _)| name);
        let paths = names.filter_map(|name| folders.get_value::<String, _>(name).ok());
        found.extend(paths.filter(|path| !path.is_empty()).map(PathBuf::from));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::guard::tests::Pc;
    use super::*;

    #[test]
    fn deleting_is_only_asked_about_never_done() {
        let pc = Pc::new();
        let folder = pc.folder(r"Data\Example");
        assert!(may_delete(&folder) && folder.is_dir());
        assert!(!may_delete(Path::new(r"C:\Windows\System32")));
        assert!(!may_delete(&pc.root.join("missing")));
    }
}
