use core::iter;
use std::collections::HashSet;

use super::index::EntryId;
use super::snapshot::Snapshot;

#[cfg(test)]
mod tests;

// The entries none of whose folders is among them, in their order: deleting a folder deletes what
// it holds, so what it holds is not asked for again.
pub(crate) fn outermost(snapshot: &Snapshot, ids: &[EntryId]) -> Vec<EntryId> {
    let chosen: HashSet<EntryId> = ids.iter().copied().collect();
    let inside = |id: EntryId| {
        iter::successors(snapshot.parent(id), |&above| snapshot.parent(above))
            .any(|above| chosen.contains(&above))
    };
    ids.iter().copied().filter(|&id| !inside(id)).collect()
}
