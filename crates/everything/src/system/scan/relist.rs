use alloc::collections::BTreeSet;
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::super::win32::{self, Entry};
use super::{
    Progress, ScanError, admitted, is_followed, listed_meta, meta_of, readable, record, scan,
};
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::index::{EntryId, Index};
use crate::domain::merge::{Fresh, Kind, Relisted};
use crate::domain::snapshot::{Locator, Snapshot, named};

#[cfg(test)]
mod tests;

#[derive(Debug)]
struct Lister<'list> {
    changes: &'list Changes,
    limit: u32,
    progress: &'list Progress,
    rules: &'list ExcludeRules,
    snapshot: &'list Snapshot,
    unreadable: Mutex<Vec<String>>,
}

impl Lister<'_> {
    // A configured folder is followed, and reported when it is no folder, as a scan does with it;
    // a folder below it is read as it is, without following a link that took its place.
    fn described(&self, path: &Path, configured: bool) -> Option<Metadata> {
        let verbatim = win32::verbatim(path);
        if configured {
            let found = fs::metadata(&verbatim).ok().filter(Metadata::is_dir);
            if found.is_none() {
                record(&self.unreadable, path);
            }
            found
        } else {
            readable(&self.unreadable, fs::symlink_metadata(&verbatim), path)
        }
    }

    fn fresh(
        &self,
        known: &HashMap<&str, EntryId>,
        folder: &Path,
        entry: &Entry,
    ) -> Result<Option<Fresh>, ScanError> {
        let path = folder.join(entry.name());
        if !admitted(self.rules, entry.name(), &path) {
            return Ok(None);
        }
        let previous = known.get(entry.name()).copied();
        let meta = listed_meta(entry);
        // A kept folder whose contents changed is relisted itself, after its parent, and its own
        // date then replaces the copy listed here; a new folder takes the date of its own scan.
        let (kind, recorded) = match previous {
            _ if !is_followed(entry) => (Kind::File(previous), meta),
            Some(kept) if self.snapshot.meta(kept).is_dir() && !self.changes.arrived(&path) => {
                (Kind::Kept(kept), meta)
            }
            Some(_) | None => {
                let index = self.scanned(path)?;
                let own = index.ids().next().map_or(meta, |root| index.meta(root));
                (Kind::New(Box::new(index)), own)
            }
        };
        Ok(Some(Fresh::new(entry.name(), recorded, kind)))
    }

    fn relisted(&self, folder: EntryId) -> Result<Option<Relisted>, ScanError> {
        if self.progress.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        let path = folder_path(self.snapshot, folder);
        let configured = self.snapshot.parent(folder).is_none();
        let Some(metadata) = self.described(&path, configured) else {
            // A configured folder that is gone keeps its place, as roots do, but nothing below it.
            let emptied = Relisted::new(folder, self.snapshot.meta(folder), Vec::new());
            return Ok(configured.then_some(emptied));
        };
        let known = named(self.snapshot, folder);
        let mut children = Vec::new();
        // A file or a link in the folder's place is recorded as it is, without contents, as a
        // scan records it.
        let listing = metadata
            .is_dir()
            .then(|| readable(&self.unreadable, win32::list(&path), &path))
            .flatten();
        for entry in listing.map_or_else(Vec::new, |found| found.into_parts().1) {
            children.extend(self.fresh(&known, &path, &entry)?);
        }
        Ok(Some(Relisted::new(folder, meta_of(&metadata), children)))
    }

    fn scanned(&self, path: PathBuf) -> Result<Index, ScanError> {
        let (index, unreadable) =
            scan(&[path], self.rules, self.progress, self.limit)?.into_parts();
        self.unreadable.lock().unwrap_or_else(PoisonError::into_inner).extend(unreadable);
        Ok(index)
    }
}

#[derive(Debug)]
pub(crate) struct Relistings {
    folders: Vec<Relisted>,
    unreadable: Vec<String>,
}

impl Relistings {
    pub(crate) fn into_parts(self) -> (Vec<Relisted>, Vec<String>) {
        (self.folders, self.unreadable)
    }
}

fn excluded(rules: &ExcludeRules, path: &Path, roots: &[PathBuf]) -> bool {
    let below_a_root =
        |folder: &&Path| roots.iter().any(|root| folder.starts_with(root) && folder != root);
    path.ancestors().take_while(below_a_root).any(|folder| {
        folder.file_name().is_some_and(|name| rules.excludes_name(&name.to_string_lossy()))
            || (rules.has_path_rules() && rules.excludes_path(&folder.to_string_lossy()))
    })
}

// A drive named alone, C:, means the current folder on that drive; its root is C:\.
fn folder_path(snapshot: &Snapshot, folder: EntryId) -> PathBuf {
    let mut path = snapshot.path(folder);
    if snapshot.parent(folder).is_none() && path.ends_with(':') {
        path.push(MAIN_SEPARATOR);
    }
    PathBuf::from(path)
}

pub(crate) fn relist(
    snapshot: &Snapshot,
    changes: &Changes,
    rules: &ExcludeRules,
    progress: &Progress,
    limit: u32,
) -> Result<Relistings, ScanError> {
    let roots: Vec<PathBuf> = snapshot
        .main()
        .tree()
        .roots()
        .iter()
        .map(|&root| PathBuf::from(snapshot.name(root)))
        .collect();
    let mut locator = Locator::new(snapshot);
    let targets: BTreeSet<EntryId> = changes
        .folders()
        .filter(|folder| !excluded(rules, folder, &roots))
        .filter_map(|folder| locator.locate(&folder.to_string_lossy()))
        .collect();
    let lister =
        Lister { changes, limit, progress, rules, snapshot, unreadable: Mutex::new(Vec::new()) };
    let folders: Vec<Relisted> = targets
        .into_iter()
        .filter_map(|folder| lister.relisted(folder).transpose())
        .collect::<Result<_, _>>()?;
    let mut unreadable = lister.unreadable.into_inner().unwrap_or_else(PoisonError::into_inner);
    unreadable.sort_unstable();
    Ok(Relistings { folders, unreadable })
}
