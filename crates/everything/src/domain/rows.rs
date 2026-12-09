use core::cmp::Ordering;

use rayon::iter::{
    IndexedParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _,
};
use rayon::slice::ParallelSliceMut as _;

use super::index::EntryId;
use super::order::{Column, Direction};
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

fn chain(snapshot: &Snapshot, id: EntryId) -> Vec<EntryId> {
    let mut chain = vec![id];
    let mut current = id;
    while let Some(parent) = snapshot.parent(current) {
        chain.push(parent);
        current = parent;
    }
    chain.reverse();
    chain
}

pub(crate) fn compare(
    snapshot: &Snapshot,
    column: Column,
    left: EntryId,
    right: EntryId,
) -> Ordering {
    let (first, second) = (snapshot.meta(left), snapshot.meta(right));
    let by_meta = match column {
        Column::Name => Ordering::Equal,
        Column::Path => compare_folders(snapshot, left, right),
        Column::Size => (!first.is_dir(), first.size()).cmp(&(!second.is_dir(), second.size())),
        Column::Modified => first.modified().cmp(&second.modified()),
    };
    by_meta.then_with(|| compare_names(snapshot, left, right))
}

fn compare_folders(snapshot: &Snapshot, left: EntryId, right: EntryId) -> Ordering {
    match (snapshot.parent(left), snapshot.parent(right)) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(first), Some(second)) => {
            let (upper, lower) = (chain(snapshot, first), chain(snapshot, second));
            let differing = upper.iter().zip(&lower).find(|(one, other)| one != other);
            differing.map_or_else(
                || upper.len().cmp(&lower.len()),
                |(&one, &other)| compare_names(snapshot, one, other),
            )
        }
    }
}

fn compare_names(snapshot: &Snapshot, left: EntryId, right: EntryId) -> Ordering {
    snapshot
        .folded(left)
        .cmp(snapshot.folded(right))
        .then_with(|| snapshot.name(left).cmp(snapshot.name(right)))
        .then(left.cmp(&right))
}

fn main_rows(snapshot: &Snapshot, found: Option<&[EntryId]>, column: Column) -> Vec<EntryId> {
    let order = snapshot.main().order(column);
    let Some(matches) = found else {
        let delta = snapshot.delta();
        let shown = |id: &EntryId| !delta.is_gone(*id) && !delta.moved().contains(id.slot());
        return order.par_iter().filter(|id| shown(id)).copied().collect();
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
    order.par_iter().filter(|id| keep(id)).copied().collect()
}

pub(crate) fn sorted(
    snapshot: &Snapshot,
    matches: &Matches,
    column: Column,
    direction: Direction,
) -> Vec<EntryId> {
    let main = main_rows(snapshot, matches.main.as_deref(), column);
    let mut extra = matches.extra.clone();
    extra.sort_by(|&left, &right| compare(snapshot, column, left, right));
    let mut rows = Vec::with_capacity(main.len().saturating_add(extra.len()));
    let mut rest = main.as_slice();
    for id in extra {
        let split =
            rest.partition_point(|&row| compare(snapshot, column, row, id) == Ordering::Less);
        let (before, after) = rest.split_at_checked(split).unwrap_or((rest, &[]));
        rows.extend_from_slice(before);
        rows.push(id);
        rest = after;
    }
    rows.extend_from_slice(rest);
    if direction == Direction::Descending {
        rows.reverse();
    }
    rows
}
