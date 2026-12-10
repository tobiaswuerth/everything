use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

pub(super) const BACKSLASH: u16 = 0x5C;
const SLASH: u16 = 0x2F;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

// Verbatim paths reach past 260 characters and keep names that end in a dot or a space, which
// Windows would otherwise trim. The path must be absolute: nothing in it is resolved any more.
pub(crate) fn verbatim(path: &Path) -> PathBuf {
    PathBuf::from(OsString::from_wide(&verbatim_units(path)))
}

pub(super) fn verbatim_units(path: &Path) -> Vec<u16> {
    let text: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .map(|unit| if unit == SLASH { BACKSLASH } else { unit })
        .collect();
    if text.starts_with(&wide(r"\\?\")) {
        text
    } else if let Some(device) = text.strip_prefix(wide(r"\\.\").as_slice()) {
        [wide(r"\\?\").as_slice(), device].concat()
    } else if let Some(share) = text.strip_prefix(wide(r"\\").as_slice()) {
        [wide(r"\\?\UNC\").as_slice(), share].concat()
    } else {
        [wide(r"\\?\").as_slice(), &text].concat()
    }
}
