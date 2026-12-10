use core::ffi::c_void;
use core::ptr;
use std::fs::OpenOptions;
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::AsRawHandle as _;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_INFO, FILE_READ_ATTRIBUTES, FileIdInfo,
    GetFileInformationByHandleEx,
};

#[cfg(test)]
mod tests;

// The volume and the 128-bit file id of a file or folder: the same for every spelling of its
// path, its 8.3 alias and any junction to it, and exact on NTFS and ReFS alike.
pub(crate) fn identity(path: &Path) -> io::Result<(u64, u128)> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let mut info = FILE_ID_INFO::default();
    let size = u32::try_from(size_of::<FILE_ID_INFO>()).unwrap_or(u32::MAX);
    let target = ptr::from_mut(&mut info).cast::<c_void>();
    // SAFETY: the handle is open while file lives, and target points to a FILE_ID_INFO of the
    // size passed.
    let read =
        unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileIdInfo, target, size) };
    (read != 0)
        .then(|| (info.VolumeSerialNumber, u128::from_le_bytes(info.FileId.Identifier)))
        .ok_or_else(io::Error::last_os_error)
}
