use alloc::collections::BTreeSet;
use std::collections::HashMap;
use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::{Progress, ScanError, admitted, meta_of, readable, record, scan};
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
    fn fresh(
        &self,
        known: &HashMap<&str, EntryId>,
        entry: &DirEntry,
    ) -> Result<Option<Fresh>, ScanError> {
        let Some((name, path, metadata)) = self.listed(entry) else { return Ok(None) };
        let previous = known.get(name.as_str()).copied();
        let kind = match previous {
            _ if !metadata.is_dir() => Kind::File(previous),
            Some(kept) if self.snapshot.meta(kept).is_dir() && !self.changes.arrived(&path) => {
                Kind::Kept(kept)
            }
            Some(_) | None => Kind::New(self.scanned(path)?),
        };
        Ok(Some(Fresh::new(&name, meta_of(&metadata), kind)))
    }

    fn listed(&self, entry: &DirEntry) -> Option<(String, PathBuf, Metadata)> {
        let (name, path) = admitted(self.rules, entry)?;
        let metadata = readable(&self.unreadable, entry.metadata(), &path)?;
        Some((name, path, metadata))
    }

    fn relisted(&self, folder: EntryId) -> Result<Option<Relisted>, ScanError> {
        if self.progress.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        let path = folder_path(self.snapshot, folder);
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    record(&self.unreadable, &path);
                }
                return Ok(None);
            }
        };
        let known = named(self.snapshot, folder);
        let mut children = Vec::new();
        let entries = readable(&self.unreadable, fs::read_dir(&path), &path).into_iter().flatten();
        for entry in entries.filter_map(|entry| readable(&self.unreadable, entry, &path)) {
            children.extend(self.fresh(&known, &entry)?);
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

fn folder_path(snapshot: &Snapshot, folder: EntryId) -> PathBuf {
    let mut path = snapshot.path(folder);
    if snapshot.parent(folder).is_none() && !path.ends_with(['\\', '/']) {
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
