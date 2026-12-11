use core::iter;
use std::os::windows::ffi::OsStrExt as _;
use std::path::PathBuf;

use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};

// Explorer's question, which the window asked already, is left out; errors come back as the
// result instead of in dialogs.
const ASKED: u16 = 0x0410;
const _: () = assert!(FOF_NOCONFIRMATION | FOF_NOERRORUI == 0x0410, "ASKED is these flags");
// Into the Recycle Bin, where Windows asks before it deletes for good what the bin cannot take.
const RECYCLE: u16 = 0x4040;
const _: () = assert!(FOF_ALLOWUNDO | FOF_WANTNUKEWARNING == 0x4040, "RECYCLE is these flags");

// Deletes the paths through the shell, into the Recycle Bin when undo is wanted, and returns the
// shell's result, which is zero once it did all it was asked.
pub(crate) fn delete(paths: &[PathBuf], undo: bool) -> i32 {
    // Each path ends in a NUL and the list in another.
    let from: Vec<u16> = paths
        .iter()
        .flat_map(|path| path.as_os_str().encode_wide().chain(iter::once(0)))
        .chain([0, 0])
        .collect();
    let flags = if undo { ASKED | RECYCLE } else { ASKED };
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: flags,
        ..Default::default()
    };
    // SAFETY: the operation points at the list of paths, which outlives the call, and names no
    // window, target or progress title.
    unsafe { SHFileOperationW(&raw mut operation) }
}
