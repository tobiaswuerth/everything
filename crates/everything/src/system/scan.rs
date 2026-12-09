pub(crate) mod relist;

use core::error::Error;
use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::collections::HashMap;
use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::os::windows::fs::FileTypeExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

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
    fn child(&'scan self, scope: &rayon::Scope<'scan>, entry: &DirEntry) -> Option<Child> {
        let (name, path) = admitted(self.rules, entry)?;
        let metadata = readable(&self.unreadable, entry.metadata(), &path)?;
        let dir_key = metadata.is_dir().then(|| self.spawn(scope, path));
        Some(Child { dir_key, meta: meta_of(&metadata), name })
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
        let Some(entries) = readable(&self.unreadable, fs::read_dir(dir), dir) else { return };
        let mut children = Vec::new();
        for found in entries.filter_map(|entry| readable(&self.unreadable, entry, dir)) {
            children.extend(self.child(scope, &found));
        }
        let count = u64::try_from(children.len()).unwrap_or(u64::MAX);
        let _previous_total = self.progress.entries.fetch_add(count, Ordering::Relaxed);
        self.listings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Listing { children, key });
    }
}

fn admitted(rules: &ExcludeRules, entry: &DirEntry) -> Option<(String, PathBuf)> {
    let name = entry.file_name().to_string_lossy().into_owned();
    if rules.excludes_name(&name) {
        return None;
    }
    let path = entry.path();
    if rules.has_path_rules() && rules.excludes_path(&path.to_string_lossy()) {
        return None;
    }
    Some((name, path))
}

fn assemble(
    roots: Vec<Root>,
    mut listings: Vec<Listing>,
    keys: u32,
    limit: u32,
) -> Result<Index, ScanError> {
    let mut builder = IndexBuilder::new(limit);
    let mut ids: HashMap<u32, EntryId> = HashMap::with_capacity(widen(keys));
    for root in roots {
        let _previous = ids.insert(root.key, builder.push(None, &root.name, root.meta)?);
    }
    listings.sort_unstable_by_key(|listing| listing.key);
    for listing in listings {
        let parent = ids.get(&listing.key).copied().ok_or(BuildError::UnknownParent)?;
        for child in listing.children {
            let id = builder.push(Some(parent), &child.name, child.meta)?;
            if let Some(dir_key) = child.dir_key {
                let _previous = ids.insert(dir_key, id);
            }
        }
    }
    Ok(builder.finish())
}

fn meta_of(metadata: &Metadata) -> Meta {
    let modified = metadata.modified().map_or(0, unix_seconds);
    if metadata.is_dir() || metadata.file_type().is_symlink_dir() {
        Meta::dir(modified)
    } else {
        Meta::file(metadata.len(), modified)
    }
}

fn readable<T>(unreadable: &Mutex<Vec<String>>, result: io::Result<T>, path: &Path) -> Option<T> {
    if result.is_err() {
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
            match fs::metadata(root) {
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
        Err(before) => {
            i64::try_from(before.duration().as_secs()).map_or(i64::MIN, i64::wrapping_neg)
        }
    }
}
