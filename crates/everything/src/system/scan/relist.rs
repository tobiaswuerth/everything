use alloc::collections::BTreeSet;
use std::collections::HashMap;
use std::fs::{self, DirEntry};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use super::{Progress, ScanError, admitted, meta_of, scan};
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::index::EntryId;
use crate::domain::merge::{Fresh, Kind, Relisted};
use crate::domain::snapshot::{Snapshot, locate, named};

#[cfg(test)]
mod tests;

#[derive(Debug)]
struct Lister<'list> {
    changes: &'list Changes,
    limit: u32,
    progress: &'list Progress,
    rules: &'list ExcludeRules,
    snapshot: &'list Snapshot,
}

impl Lister<'_> {
    fn fresh(
        &self,
        known: &HashMap<&str, EntryId>,
        entry: &DirEntry,
    ) -> Result<Option<Fresh>, ScanError> {
        let Some((name, path)) = admitted(self.rules, entry) else { return Ok(None) };
        let Ok(metadata) = entry.metadata() else { return Ok(None) };
        let previous = known.get(name.as_str()).copied();
        let kind = match previous {
            _ if !metadata.is_dir() => Kind::File(previous),
            Some(kept) if self.snapshot.meta(kept).is_dir() && !self.changes.arrived(&path) => {
                Kind::Kept(kept)
            }
            Some(_) | None => {
                Kind::New(scan(&[path], self.rules, self.progress, self.limit)?.into_parts().0)
            }
        };
        Ok(Some(Fresh::new(&name, meta_of(&metadata), kind)))
    }

    fn relisted(&self, folder: EntryId) -> Result<Option<Relisted>, ScanError> {
        if self.progress.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        let path = folder_path(self.snapshot, folder);
        let (Ok(metadata), Ok(entries)) = (fs::metadata(&path), fs::read_dir(&path)) else {
            return Ok(None);
        };
        let known = named(self.snapshot, folder);
        let mut children = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            children.extend(self.fresh(&known, &entry)?);
        }
        Ok(Some(Relisted::new(folder, meta_of(&metadata), children)))
    }
}

fn excluded(rules: &ExcludeRules, path: &Path) -> bool {
    path.ancestors().any(|folder| {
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
) -> Result<Vec<Relisted>, ScanError> {
    let targets: BTreeSet<EntryId> = changes
        .folders()
        .filter(|folder| !excluded(rules, folder))
        .filter_map(|folder| locate(snapshot, &folder.to_string_lossy()))
        .collect();
    let lister = Lister { changes, limit, progress, rules, snapshot };
    targets.into_iter().filter_map(|folder| lister.relisted(folder).transpose()).collect()
}
