use alloc::sync::Arc;
use core::ops::Deref;

use rayon::iter::{
    IndexedParallelIterator as _, IntoParallelRefIterator as _, ParallelExtend as _,
    ParallelIterator,
};
use rayon::slice::ParallelSliceMut as _;

use super::index::EntryId;
use super::order::{Catalog, Column, Direction, MetaKey, NameKey, meta_key, type_key};
use super::snapshot::Snapshot;

#[cfg(test)]
mod tests;

const CHUNK: usize = 1 << 16;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Matches {
    extra: Vec<EntryId>,
    main: Option<Vec<EntryId>>,
}

impl Matches {
    pub(crate) const fn new(main: Option<Vec<EntryId>>, extra: Vec<EntryId>) -> Self {
        Self { extra, main }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Rows {
    Listed(Vec<EntryId>),
    Order(Arc<Catalog>, Column),
}

impl Deref for Rows {
    type Target = [EntryId];

    fn deref(&self) -> &[EntryId] {
        match self {
            Self::Listed(rows) => rows,
            Self::Order(catalog, column) => catalog.order(*column),
        }
    }
}

// Compared field by field: the column's metadata, the type, the folders from the root down, then
// the name.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SortKey<'names>(MetaKey, (u8, &'names str), Vec<NameKey<'names>>, NameKey<'names>);

fn folder_keys(snapshot: &Snapshot, id: EntryId) -> Vec<NameKey<'_>> {
    let mut folders = Vec::new();
    let mut current = snapshot.parent(id);
    while let Some(folder) = current {
        folders.push(name_key(snapshot, folder));
        current = snapshot.parent(folder);
    }
    folders.reverse();
    folders
}

fn main_rows(
    snapshot: &Snapshot,
    found: Option<&[EntryId]>,
    column: Column,
    room: usize,
) -> Vec<EntryId> {
    let order = snapshot.main().order(column);
    let Some(matches) = found else {
        let delta = snapshot.delta();
        let shown = |id: &EntryId| !delta.is_gone(*id) && !delta.changed().contains(id.slot());
        return with_room(order.len(), room, order.par_iter().filter(|id| shown(id)).copied());
    };
    let mut selected = vec![false; order.len()];
    selected.par_chunks_mut(CHUNK).enumerate().for_each(|(chunk, slots)| {
        let start = chunk.saturating_mul(CHUNK);
        let end = start.saturating_add(slots.len());
        let first = matches.partition_point(|id| id.slot() < start);
        let within =
            matches.get(first..).unwrap_or_default().iter().take_while(|id| id.slot() < end);
        within.for_each(|id| {
            slots
                .get_mut(id.slot().saturating_sub(start))
                .into_iter()
                .for_each(|slot| *slot = true);
        });
    });
    let keep = |id: &EntryId| selected.get(id.slot()).copied().unwrap_or_default();
    with_room(matches.len(), room, order.par_iter().filter(|id| keep(id)).copied())
}

fn merged<K, F>(mut rows: Vec<EntryId>, extra: &[EntryId], key: F) -> Vec<EntryId>
where
    K: Ord,
    F: Fn(EntryId) -> K,
{
    let mut keyed: Vec<(K, EntryId)> = extra.iter().map(|&id| (key(id), id)).collect();
    keyed.sort_unstable();
    let mut end = rows.len();
    rows.resize(end.saturating_add(keyed.len()), EntryId::from_raw(0));
    for (before, (place, id)) in keyed.into_iter().enumerate().rev() {
        let split = rows.get(..end).unwrap_or_default().partition_point(|&row| key(row) < place);
        let at = split.saturating_add(before);
        rows.copy_within(split..end, at.saturating_add(1));
        rows.get_mut(at).into_iter().for_each(|slot| *slot = id);
        end = split;
    }
    rows
}

fn name_key(snapshot: &Snapshot, id: EntryId) -> NameKey<'_> {
    NameKey::new(snapshot.folded(id), snapshot.name(id), id)
}

fn sort_key(snapshot: &Snapshot, column: Column, id: EntryId) -> SortKey<'_> {
    let folders = if column == Column::Path { folder_keys(snapshot, id) } else { Vec::new() };
    let meta = snapshot.meta(id);
    let kind =
        if column == Column::Type { type_key(snapshot.folded(id), meta.is_dir()) } else { (0, "") };
    SortKey(meta_key(column, meta), kind, folders, name_key(snapshot, id))
}

pub(crate) fn sorted(
    snapshot: &Snapshot,
    matches: &Matches,
    column: Column,
    direction: Direction,
) -> Rows {
    let unchanged = matches.main.is_none() && snapshot.delta().sizes().0 == 0;
    if unchanged && direction == Direction::Ascending {
        return Rows::Order(Arc::clone(snapshot.main()), column);
    }
    let main = main_rows(snapshot, matches.main.as_deref(), column, matches.extra.len());
    let mut rows = merged(main, &matches.extra, |id| sort_key(snapshot, column, id));
    if direction == Direction::Descending {
        rows.reverse();
        // Entries without a date come last in either direction.
        let undated = rows.iter().take_while(|&&id| meta_key(column, snapshot.meta(id)).undated());
        let count = undated.count();
        rows.rotate_left(count);
    }
    Rows::Listed(rows)
}

fn with_room<I>(expected: usize, room: usize, rows: I) -> Vec<EntryId>
where
    I: ParallelIterator<Item = EntryId>,
{
    let mut listed = Vec::with_capacity(expected.saturating_add(room));
    listed.par_extend(rows);
    listed
}
