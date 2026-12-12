use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt as _;
use std::path::Path;

use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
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
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    // The buffer holds the longest path there is, so the name always fits.
    buffer.truncate(usize::try_from(written).unwrap_or(usize::MAX));
    let last = buffer.rsplit(|&unit| unit == BACKSLASH).next().unwrap_or_default();
    Ok(OsString::from_wide(last))
}

// Whether Windows takes the two names for one: equal but for case, by its own table of upper
// cases, as its file systems compare names. Letters that share an upper case only in Unicode's
// wider rules stay apart, such as long s and s, final and medial sigma, or the Kelvin sign and k.
pub(crate) fn same_name(left: &str, right: &str) -> bool {
    let (first, second): (Vec<u16>, Vec<u16>) =
        (left.encode_utf16().collect(), right.encode_utf16().collect());
    let length = |units: &[u16]| i32::try_from(units.len()).unwrap_or(i32::MAX);
    // SAFETY: each buffer holds at least the length given and outlives the call.
    let outcome = unsafe {
        CompareStringOrdinal(first.as_ptr(), length(&first), second.as_ptr(), length(&second), 1)
    };
    outcome == CSTR_EQUAL
}
