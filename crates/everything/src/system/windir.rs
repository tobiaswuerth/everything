use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(test)]
mod tests;

// Without a full path, programs and fonts would be looked up relative to the current folder or
// this program's own folder.
pub(crate) fn folder(windir: Option<OsString>) -> Result<PathBuf, String> {
    windir.map(PathBuf::from).filter(|folder| folder.is_absolute()).ok_or_else(|| {
        "the WINDIR environment variable does not name the Windows folder; set it, usually to \
         C:\\Windows, and start everything again"
            .to_owned()
    })
}
