use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt as _;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::GetLongPathNameW;

use super::path::{BACKSLASH, verbatim_units};

#[cfg(test)]
mod tests;

// The longest path Windows handles, in UTF-16 units with the final NUL.
const LONGEST_PATH: usize = 0x8000;

// The name the file system keeps for the last part of an existing path; an 8.3 alias (PROGRA~1)
// becomes the name it stands for, any other name stays as it is.
pub(crate) fn long_name(path: &Path) -> io::Result<OsString> {
    let mut input = verbatim_units(path);
    input.push(0);
    let mut buffer = vec![0_u16; LONGEST_PATH];
    let capacity = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    // SAFETY: input is NUL-terminated and outlives the call, and buffer is writable for the
    // capacity passed, which is its length.
    let written = unsafe { GetLongPathNameW(input.as_ptr(), buffer.as_mut_ptr(), capacity) };
    let length = usize::try_from(written).unwrap_or(usize::MAX);
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    let long = buffer.get(..length).ok_or_else(|| io::Error::other("the path is too long"))?;
    let last = long.rsplit(|&unit| unit == BACKSLASH).next().unwrap_or_default();
    Ok(OsString::from_wide(last))
}
