use core::iter;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

use crate::domain::changes::Changes;
use crate::domain::index::EntryId;
use crate::domain::snapshot::{Locator, Snapshot, children};

#[cfg(test)]
mod tests;

// What a live update read again: every relisted folder and its entries, and the whole of each
// entry that arrived or that is no folder on both sides. Folders it kept were not read again, so
// what was unreadable below them still is.
#[derive(Debug)]
pub(crate) struct Scope<'relist> {
    after: &'relist Snapshot,
    before: &'relist Snapshot,
    changes: &'relist Changes,
}

impl<'relist> Scope<'relist> {
    // `below` is the name of the entry's ancestor right inside the folder, none for the folder itself.
    fn covers(&self, located: &mut Located<'relist>, folder: &Path, below: Option<&OsStr>) -> bool {
        let Some(child) = below else { return true };
        let unchanged = folder_in(&mut located.before, self.before, folder, child).is_some()
            && folder_in(&mut located.after, self.after, folder, child).is_some()
            && !self.changes.arrived(&folder.join(child));
        !unchanged
    }

    pub(crate) const fn new(
        before: &'relist Snapshot,
        after: &'relist Snapshot,
        changes: &'relist Changes,
    ) -> Self {
        Self { after, before, changes }
    }

    // A changed folder that the index does not hold as it is named was not relisted itself: the
    // relist read the nearest folder above it, which the changes name anyway, or skipped it.
    pub(crate) fn refreshed(&self, previous: &[String], found: Vec<String>) -> Vec<String> {
        let mut located =
            Located { after: Locator::new(self.after), before: Locator::new(self.before) };
        let relisted: HashSet<&Path> = self
            .changes
            .folders()
            .filter(|&folder| exact(&mut located.before, self.before, folder).is_some())
            .collect();
        let mut unreadable: Vec<String> = previous
            .iter()
            .filter(|entry| {
                let path = Path::new(entry.as_str());
                let inside = iter::once(None).chain(path.ancestors().map(Path::file_name));
                let covered = path.ancestors().zip(inside).any(|(folder, below)| {
                    relisted.contains(folder) && self.covers(&mut located, folder, below)
                });
                !covered
            })
            .cloned()
            .collect();
        unreadable.extend(found);
        unreadable.sort_unstable();
        unreadable
    }
}

#[derive(Debug)]
struct Located<'relist> {
    after: Locator<'relist>,
    before: Locator<'relist>,
}

fn exact(locator: &mut Locator<'_>, snapshot: &Snapshot, folder: &Path) -> Option<EntryId> {
    locator.locate(&folder.to_string_lossy()).filter(|&id| Path::new(&snapshot.path(id)) == folder)
}

fn folder_in(
    locator: &mut Locator<'_>,
    snapshot: &Snapshot,
    folder: &Path,
    child: &OsStr,
) -> Option<EntryId> {
    let parent = exact(locator, snapshot, folder)?;
    children(snapshot, parent)
        .into_iter()
        .find(|&id| snapshot.meta(id).is_dir() && OsStr::new(snapshot.name(id)) == child)
}
