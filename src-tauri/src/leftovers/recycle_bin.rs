//! Moves a folder or file to the Recycle Bin, and back. The bin is a folder on each drive, so both ways are a plain
//! rename: all of it goes or none of it, however big it is.
//!
//! What the bin can't take (too big for it, or the bin is turned off) Windows would delete for good. `Watcher` stops that.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_EARLYFAILURE,
    FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
    IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{Error, HRESULT, HSTRING, PCWSTR, Ref, Result as WindowsResult, implement};
use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

use super::Problem;
use super::folders::wide;

/// What Windows calls a thing in the bin: `$R` and some letters. Beside it lies the same name with `$I`, which says
/// where it came from.
const THING: &str = "$R";
const ORIGIN: &str = "$I";

/// `COPYENGINE_E_SHARING_VIOLATION_SRC` and `_DEST` from Windows' `sherrors.h`: a program has a file in it open.
const IN_USE: [HRESULT; 2] = [HRESULT(0x8027_0027_u32 as i32), HRESULT(0x8027_0028_u32 as i32)];

/// Where it is in the bin now. `None` if Windows didn't say; `find` may still know.
pub fn put_in(path: &Path) -> Result<Option<PathBuf>, Problem> {
    let place = path.to_path_buf();
    // Windows' file dialogs and operations want a thread of their own kind, which the worker threads aren't.
    let moved = std::thread::spawn(move || in_shell_thread(|| recycle(&place)));
    let (result, seen) = moved.join().map_err(|_| Problem::Refused)?;
    // What counts is whether it is gone, not what Windows says about it. If it is in the bin, a new one took its place.
    let in_bin = seen.place.filter(|thing| thing.symlink_metadata().is_ok());
    if in_bin.is_some() || path.symlink_metadata().is_err() {
        return Ok(in_bin);
    }
    Err(match result {
        _ if seen.wont_fit => Problem::TooBig,
        Err(error) if IN_USE.contains(&error.code()) => Problem::InUse,
        _ => Problem::Refused,
    })
}

/// Puts it back where it was. Never replaces what is there now.
pub fn take_out(from: &Path, to: &Path) -> Result<(), Problem> {
    if to.symlink_metadata().is_ok() {
        return Err(Problem::InTheWay);
    }
    fs::create_dir_all(to.parent().ok_or(Problem::Refused)?).map_err(|_| Problem::Refused)?;
    // SAFETY: both texts end with a zero and outlive the call. Without flags it refuses when something is in the way.
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 0) } == 0 {
        return Err(Problem::Refused);
    }
    // The bin would go on listing it. If this fails, it lists something that is gone: harmless.
    let _ = origin_file(from).map(fs::remove_file);
    Ok(())
}

/// The newest thing in the bin that came from this place: for when WinOrchard ended before it could note where it went.
pub fn find(original: &Path) -> Option<PathBuf> {
    let bins = original.ancestors().last()?.join("$Recycle.Bin");
    // One for each account; Windows only lets us read our own.
    let own = fs::read_dir(bins).ok()?.flatten();
    let files = own.filter_map(|bin| fs::read_dir(bin.path()).ok()).flatten().flatten();
    let came_from_there = files.filter_map(|file| {
        let name = file.file_name().to_str()?.strip_prefix(ORIGIN)?.to_string();
        let (deleted_at, origin) = read_origin(&fs::read(file.path()).ok()?)?;
        let thing = file.path().with_file_name(format!("{THING}{name}"));
        let is_it = origin.eq_ignore_ascii_case(original.to_str()?) && thing.symlink_metadata().is_ok();
        is_it.then_some((deleted_at, thing))
    });
    came_from_there
        .max_by_key(|(deleted_at, _)| *deleted_at)
        .map(|(_, thing)| thing)
}

fn origin_file(thing: &Path) -> Option<PathBuf> {
    let name = thing.file_name()?.to_str()?.strip_prefix(THING)?;
    Some(thing.with_file_name(format!("{ORIGIN}{name}")))
}

/// Since Windows 10: version 2, size, time (8 bytes each), the length of the path (4), then the path in UTF-16.
fn read_origin(bytes: &[u8]) -> Option<(u64, String)> {
    let number = |at: usize| Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?));
    if number(0)? != 2 {
        return None;
    }
    let letters: Vec<u16> = bytes
        .get(28..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect();
    Some((number(16)?, String::from_utf16(&letters).ok()?))
}

/// What `Watcher` saw.
#[derive(Default)]
struct Seen {
    place: Option<PathBuf>,
    wont_fit: bool,
}

fn in_shell_thread<T>(work: impl FnOnce() -> T) -> T {
    // SAFETY: this thread is ours alone; everything `work` made is dropped before the matching call.
    let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let result = work();
    if started.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

fn recycle(path: &Path) -> (WindowsResult<()>, Seen) {
    let watcher = Watcher::default();
    let (place, wont_fit) = (Rc::clone(&watcher.place), Rc::clone(&watcher.wont_fit));
    let result = recycle_watched(path, watcher.into());
    let seen = Seen {
        place: place.take(),
        wont_fit: wont_fit.get(),
    };
    (result, seen)
}

fn recycle_watched(path: &Path, watcher: IFileOperationProgressSink) -> WindowsResult<()> {
    let to_the_bin = FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE;
    // Without connected elements: Windows would take "Page_files" along with "Page.html".
    let only_this = FOF_NO_CONNECTED_ELEMENTS | FOFX_EARLYFAILURE;
    let quietly = FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI;
    // SAFETY: plain COM calls on this thread, with values that outlive them.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(to_the_bin | only_this | quietly)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        operation.DeleteItem(&item, &watcher)?;
        operation.PerformOperations()
    }
}

/// Windows asks it before each deletion, and tells it where the thing went.
#[implement(IFileOperationProgressSink)]
#[derive(Default)]
struct Watcher {
    place: Rc<RefCell<Option<PathBuf>>>,
    wont_fit: Rc<Cell<bool>>,
    was_asked: Cell<bool>,
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Watcher_Impl {
    /// Windows asks once for the whole thing. If it asks again, it couldn't move that and has begun to delete what is
    /// inside piece by piece.
    fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> WindowsResult<()> {
        let goes_to_the_bin = flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0;
        if self.was_asked.replace(true) || !goes_to_the_bin {
            self.wont_fit.set(true);
            return Err(Error::from(E_ABORT));
        }
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _flags: u32,
        _item: Ref<IShellItem>,
        result: HRESULT,
        in_bin: Ref<IShellItem>,
    ) -> WindowsResult<()> {
        // After a failure nothing went, so a place named then isn't one in the bin.
        if let Some(item) = in_bin.as_ref().filter(|_| result.is_ok()) {
            // SAFETY: Windows hands over a text that ends with a zero; it is copied, then given back.
            unsafe {
                let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                self.place.replace(name.to_string().ok().map(PathBuf::from));
                CoTaskMemFree(Some(name.0.cast()));
            }
        }
        Ok(())
    }

    // The interface wants all of these; nothing here copies, moves, renames or creates.
    fn StartOperations(&self) -> WindowsResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> WindowsResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WindowsResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WindowsResult<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> WindowsResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WindowsResult<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> WindowsResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WindowsResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WindowsResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WindowsResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WindowsResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WindowsResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WindowsResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WindowsResult<()> {
        Ok(())
    }
}

/// These use the real Recycle Bin, and take everything out again.
#[cfg(test)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;

    use super::super::guard::tests::Pc;
    use super::*;

    fn folder_with_file(pc: &Pc) -> PathBuf {
        let folder = pc.folder(r"Data\Example Player");
        fs::create_dir_all(folder.join("inside")).unwrap();
        fs::write(folder.join(r"inside\settings.json"), "12345").unwrap();
        folder
    }

    #[test]
    fn a_folder_goes_and_comes_back_the_same() {
        let pc = Pc::new();
        let folder = folder_with_file(&pc);
        let in_bin = put_in(&folder).unwrap().unwrap();
        assert!(!folder.exists() && in_bin.is_dir());
        assert_eq!(find(&folder), Some(in_bin.clone()), "also without having noted it");
        take_out(&in_bin, &folder).unwrap();
        assert_eq!(
            fs::read_to_string(folder.join(r"inside\settings.json")).unwrap(),
            "12345"
        );
        assert!(!in_bin.exists() && !origin_file(&in_bin).unwrap().exists());
        assert_eq!(find(&folder), None);
    }

    #[test]
    fn nothing_is_replaced_when_something_is_there_again() {
        let pc = Pc::new();
        let folder = folder_with_file(&pc);
        let in_bin = put_in(&folder).unwrap().unwrap();
        fs::create_dir(&folder).unwrap();
        assert_eq!(take_out(&in_bin, &folder), Err(Problem::InTheWay));
        fs::remove_dir(&folder).unwrap();
        // The folder around it may be gone too.
        fs::remove_dir(folder.parent().unwrap()).unwrap();
        take_out(&in_bin, &folder).unwrap();
        assert!(folder.join(r"inside\settings.json").is_file());
    }

    #[test]
    fn a_folder_with_an_open_file_stays_whole() {
        let pc = Pc::new();
        let folder = folder_with_file(&pc);
        fs::write(folder.join("another.txt"), "").unwrap();
        const OTHERS_MAY_READ: u32 = 1;
        let open = fs::OpenOptions::new()
            .read(true)
            .share_mode(OTHERS_MAY_READ)
            .open(folder.join(r"inside\settings.json"));
        assert_eq!(put_in(&folder), Err(Problem::InUse));
        drop(open);
        assert!(folder.join("another.txt").is_file() && folder.join(r"inside\settings.json").is_file());
    }

    #[test]
    fn where_a_thing_came_from_is_read_from_the_bins_own_note() {
        let mut note = vec![2, 0, 0, 0, 0, 0, 0, 0];
        note.extend(5u64.to_le_bytes());
        note.extend(77u64.to_le_bytes());
        note.extend(4u32.to_le_bytes());
        note.extend("C:\\é\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(read_origin(&note), Some((77, "C:\\é".into())));
        assert_eq!(read_origin(&note[..20]), None, "cut off");
        note[0] = 1;
        assert_eq!(read_origin(&note), None, "written by an older Windows");
    }
}
