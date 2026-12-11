use core::ffi::c_void;
use core::ptr;
use std::io;
use std::path::Path;

use super::path::{BACKSLASH, verbatim_units};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FindClose, FindExInfoBasic,
    FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
};

#[cfg(test)]
mod tests;

const NAME_SURROGATE: u32 = 0x2000_0000;
const TICKS_PER_SECOND: i128 = 10_000_000;
// Windows counts 100-nanosecond ticks from 1601-01-01; this many lie before 1970-01-01.
const TICKS_BEFORE_1970: i128 = 116_444_736_000_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    attributes: u32,
    created: u64,
    modified: u64,
    name: String,
    reparse_tag: u32,
    size: u64,
}

impl Entry {
    pub(crate) fn created_seconds(&self) -> i64 {
        seconds(self.created)
    }

    fn found(data: &WIN32_FIND_DATAW) -> Self {
        let units = &data.cFileName;
        let length = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
        let name = String::from_utf16_lossy(units.get(..length).unwrap_or_default());
        let size = (u64::from(data.nFileSizeHigh) << 32_u32) | u64::from(data.nFileSizeLow);
        Self {
            attributes: data.dwFileAttributes,
            created: ticks(data.ftCreationTime),
            modified: ticks(data.ftLastWriteTime),
            name,
            reparse_tag: data.dwReserved0,
            size,
        }
    }

    pub(crate) const fn is_directory(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }

    // Junctions and symbolic links name another place: they are listed, never followed.
    pub(crate) const fn is_link(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            && self.reparse_tag & NAME_SURROGATE != 0
    }

    pub(crate) fn modified_seconds(&self) -> i64 {
        seconds(self.modified)
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) const fn size(&self) -> u64 {
        self.size
    }
}

#[derive(Debug, Default)]
pub(crate) struct Listing {
    entries: Vec<Entry>,
    own: Option<Entry>,
}

impl Listing {
    fn add(&mut self, entry: Entry) {
        match entry.name.as_str() {
            "." => self.own = Some(entry),
            ".." => {}
            _ => self.entries.push(entry),
        }
    }

    // The folder's own entry, ".", carries its exact times; its parent's listing holds a copy that
    // Windows refreshes only once the folder is opened again.
    pub(crate) fn into_parts(self) -> (Option<Entry>, Vec<Entry>) {
        (self.own, self.entries)
    }
}

// Closes the search however the listing ends.
#[derive(Debug)]
struct Search(HANDLE);

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by FindFirstFileExW and is closed once, here.
        let _closed = unsafe { FindClose(self.0) };
    }
}

fn code(error: &io::Error) -> Option<u32> {
    u32::try_from(error.raw_os_error()?).ok()
}

// A folder with no entries at all, not even ".", reports that nothing matched.
fn empty_or(error: io::Error) -> io::Result<Listing> {
    if code(&error) == Some(ERROR_FILE_NOT_FOUND) { Ok(Listing::default()) } else { Err(error) }
}

fn ended(error: io::Error, listing: Listing) -> io::Result<Listing> {
    if code(&error) == Some(ERROR_NO_MORE_FILES) { Ok(listing) } else { Err(error) }
}

pub(crate) fn list(folder: &Path) -> io::Result<Listing> {
    let pattern = search_pattern(folder);
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: pattern is a NUL-terminated wide string that lives across the call, data is a
    // writable WIN32_FIND_DATAW as FindExInfoBasic requires, and no search filter is passed.
    let handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            ptr::from_mut(&mut data).cast::<c_void>(),
            FindExSearchNameMatch,
            ptr::null(),
            // Large fetches made scans of many small folders no faster.
            0,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return empty_or(io::Error::last_os_error());
    }
    let search = Search(handle);
    let mut listing = Listing::default();
    loop {
        listing.add(Entry::found(&data));
        // SAFETY: the search handle is open until `search` drops, and data is writable.
        let more = unsafe { FindNextFileW(search.0, &raw mut data) };
        if more == 0 {
            return ended(io::Error::last_os_error(), listing);
        }
    }
}

fn search_pattern(folder: &Path) -> Vec<u16> {
    let mut pattern = verbatim_units(folder);
    if pattern.last() != Some(&BACKSLASH) {
        pattern.push(BACKSLASH);
    }
    pattern.extend("*".encode_utf16());
    pattern.push(0);
    pattern
}

// Whole seconds since 1970 from a file time's 100 ns ticks since 1601, rounded down.
fn seconds(ticks: u64) -> i64 {
    let since_1970 = i128::from(ticks).saturating_sub(TICKS_BEFORE_1970);
    i64::try_from(since_1970.div_euclid(TICKS_PER_SECOND)).unwrap_or(i64::MAX)
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32_u32) | u64::from(time.dwLowDateTime)
}
