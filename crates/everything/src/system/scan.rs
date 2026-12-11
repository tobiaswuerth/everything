pub(crate) mod relist;

use core::error::Error;
use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::io;
use std::os::windows::fs::FileTypeExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use super::win32::{self, Entry};
use crate::domain::filter::ExcludeRules;
use crate::domain::index::{BuildError, EntryId, Index, IndexBuilder, Meta, widen};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScanError {
    Build(BuildError),
    Cancelled,
}

impl fmt::Display for ScanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Build(error) => error.fmt(formatter),
            Self::Cancelled => formatter.write_str("the scan was cancelled"),
        }
    }
}

impl Error for ScanError {}

impl From<BuildError> for ScanError {
    fn from(error: BuildError) -> Self {
        Self::Build(error)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Progress {
    cancelled: AtomicBool,
    entries: AtomicU64,
}

impl Progress {
    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub(crate) fn entries(&self) -> u64 {
        self.entries.load(Ordering::Relaxed)
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

// Where a full scan finds what the indexed folders hold: the disk, or a made-up tree in tests.
pub(crate) trait Scanner: fmt::Debug + Send + Sync {
    fn scan(
        &self,
        roots: &[PathBuf],
        rules: &ExcludeRules,
        progress: &Progress,
        limit: u32,
    ) -> Result<ScanReport, ScanError>;
}

// Reads the indexed folders from the disk.
#[derive(Debug)]
pub(crate) struct DiskScanner;

impl Scanner for DiskScanner {
    fn scan(
        &self,
        roots: &[PathBuf],
        rules: &ExcludeRules,
        progress: &Progress,
        limit: u32,
    ) -> Result<ScanReport, ScanError> {
        scan(roots, rules, progress, limit)
    }
}

#[derive(Debug)]
pub(crate) struct ScanReport {
    index: Index,
    unreadable: Vec<String>,
}

impl ScanReport {
    pub(crate) fn into_parts(self) -> (Index, Vec<String>) {
        (self.index, self.unreadable)
    }

    pub(crate) const fn new(index: Index, unreadable: Vec<String>) -> Self {
        Self { index, unreadable }
    }
}

#[derive(Debug)]
struct Child {
    dir_key: Option<u32>,
    meta: Meta,
    name: String,
}

#[derive(Debug)]
struct Listing {
    children: Vec<Child>,
    key: u32,
    own: Option<Meta>,
}

#[derive(Debug)]
struct Root {
    key: u32,
    meta: Meta,
    name: String,
}

#[derive(Debug)]
struct Walker<'scan> {
    listings: Mutex<Vec<Listing>>,
    next_key: AtomicU32,
    progress: &'scan Progress,
    rules: &'scan ExcludeRules,
    unreadable: Mutex<Vec<String>>,
}

impl<'scan> Walker<'scan> {
    fn child(&'scan self, scope: &rayon::Scope<'scan>, dir: &Path, entry: &Entry) -> Option<Child> {
        let path = dir.join(entry.name());
        if !admitted(self.rules, entry.name(), &path) {
            return None;
        }
        let dir_key = is_followed(entry).then(|| self.spawn(scope, path));
        Some(Child { dir_key, meta: listed_meta(entry), name: entry.name().to_owned() })
    }

    fn spawn(&'scan self, scope: &rayon::Scope<'scan>, dir: PathBuf) -> u32 {
        let key = self.next_key.fetch_add(1, Ordering::Relaxed);
        scope.spawn(move |inner| self.walk(inner, &dir, key));
        key
    }

    fn walk(&'scan self, scope: &rayon::Scope<'scan>, dir: &Path, key: u32) {
        if self.progress.is_cancelled() {
            return;
        }
        let Some(listing) = readable(&self.unreadable, win32::list(dir), dir) else { return };
        let (own_entry, entries) = listing.into_parts();
        let children: Vec<Child> =
            entries.iter().filter_map(|entry| self.child(scope, dir, entry)).collect();
        let count = u64::try_from(children.len()).unwrap_or(u64::MAX);
        let _previous_total = self.progress.entries.fetch_add(count, Ordering::Relaxed);
        let own = own_entry.as_ref().map(listed_meta);
        self.listings.lock().unwrap_or_else(PoisonError::into_inner).push(Listing {
            children,
            key,
            own,
        });
    }
}

fn admitted(rules: &ExcludeRules, name: &str, path: &Path) -> bool {
    !(rules.excludes_name(name)
        || (rules.has_path_rules() && rules.excludes_path(&path.to_string_lossy())))
}

fn assemble(
    roots: Vec<Root>,
    mut listings: Vec<Listing>,
    keys: u32,
    limit: u32,
) -> Result<Index, ScanError> {
    let mut builder = IndexBuilder::new(limit);
    let mut ids: HashMap<u32, EntryId> = HashMap::with_capacity(widen(keys));
    let own: HashMap<u32, Meta> =
        listings.iter().filter_map(|listing| Some((listing.key, listing.own?))).collect();
    for root in roots {
        let _previous = ids.insert(root.key, builder.push(None, &root.name, root.meta)?);
    }
    listings.sort_unstable_by_key(|listing| listing.key);
    for listing in listings {
        let parent = ids.get(&listing.key).copied().ok_or(BuildError::UnknownParent)?;
        for child in listing.children {
            let own_time = child.dir_key.and_then(|key| own.get(&key).copied());
            let id = builder.push(Some(parent), &child.name, exact(child.meta, own_time))?;
            if let Some(dir_key) = child.dir_key {
                let _previous = ids.insert(dir_key, id);
            }
        }
    }
    Ok(builder.finish())
}

// Junctions and symbolic links are listed as what they name, but never followed.
const fn is_followed(entry: &Entry) -> bool {
    entry.is_directory() && !entry.is_link()
}

// A folder's date in its parent's listing is a copy that Windows refreshes only once the folder is
// opened again; the folder's own entry, read when it is listed, holds the current date.
fn exact(listed: Meta, own: Option<Meta>) -> Meta {
    own.unwrap_or(listed)
}

fn listed_meta(entry: &Entry) -> Meta {
    let meta = if entry.is_directory() {
        Meta::dir(entry.modified_seconds())
    } else {
        Meta::file(entry.size(), entry.modified_seconds())
    };
    meta.with_created(entry.created_seconds())
}

fn meta_of(metadata: &Metadata) -> Meta {
    let modified = metadata.modified().map_or(0, unix_seconds);
    let meta = if metadata.is_dir() || metadata.file_type().is_symlink_dir() {
        Meta::dir(modified)
    } else {
        Meta::file(metadata.len(), modified)
    };
    meta.with_created(metadata.created().map_or(0, unix_seconds))
}

// A folder that is gone, or is no folder any more, is not unreadable: it is just not there.
fn readable<T>(unreadable: &Mutex<Vec<String>>, result: io::Result<T>, path: &Path) -> Option<T> {
    let gone = |error: &io::Error| {
        matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
    };
    if result.as_ref().err().is_some_and(|error| !gone(error)) {
        record(unreadable, path);
    }
    result.ok()
}

fn record(unreadable: &Mutex<Vec<String>>, path: &Path) {
    unreadable
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_string_lossy().into_owned());
}

fn root_name(path: &Path) -> String {
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() { text.into_owned() } else { trimmed.to_owned() }
}

pub(crate) fn scan(
    roots: &[PathBuf],
    rules: &ExcludeRules,
    progress: &Progress,
    limit: u32,
) -> Result<ScanReport, ScanError> {
    let walker = Walker {
        listings: Mutex::new(Vec::new()),
        next_key: AtomicU32::new(0),
        progress,
        rules,
        unreadable: Mutex::new(Vec::new()),
    };
    let mut found = Vec::new();
    rayon::scope(|scope| {
        for root in roots {
            match fs::metadata(win32::verbatim(root)) {
                Ok(metadata) if metadata.is_dir() => found.push(Root {
                    key: walker.spawn(scope, root.clone()),
                    meta: meta_of(&metadata),
                    name: root_name(root),
                }),
                Ok(_) | Err(_) => record(&walker.unreadable, root),
            }
        }
    });
    if progress.is_cancelled() {
        return Err(ScanError::Cancelled);
    }
    let keys = walker.next_key.into_inner();
    let listings = walker.listings.into_inner().unwrap_or_else(PoisonError::into_inner);
    let mut unreadable = walker.unreadable.into_inner().unwrap_or_else(PoisonError::into_inner);
    unreadable.sort_unstable();
    Ok(ScanReport { index: assemble(found, listings, keys, limit)?, unreadable })
}

fn unix_seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).unwrap_or(i64::MAX),
        // Whole seconds round down before 1970 too, as in directory listings.
        Err(before) => {
            let span = before.duration();
            let seconds = span.as_secs().saturating_add(u64::from(span.subsec_nanos() > 0));
            i64::try_from(seconds).map_or(i64::MIN, i64::wrapping_neg)
        }
    }
}
