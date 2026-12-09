use std::sync::OnceLock;

use rayon::slice::ParallelSliceMut as _;
use serde::{Deserialize, Serialize};

use super::index::{EntryId, Index, Meta};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Column {
    Modified,
    Name,
    Path,
    Size,
}

impl Column {
    pub(crate) const ALL: [Self; 4] = [Self::Name, Self::Path, Self::Size, Self::Modified];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Path => "Path",
            Self::Size => "Size",
            Self::Modified => "Date Modified",
        }
    }

    const fn slot(self) -> usize {
        match self {
            Self::Name => 0,
            Self::Path => 1,
            Self::Size => 2,
            Self::Modified => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Ascending,
    Descending,
}

impl Direction {
    pub(crate) const fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Catalog {
    index: Index,
    name_ranks: OnceLock<Vec<u32>>,
    orders: [OnceLock<Vec<EntryId>>; 4],
}

impl Catalog {
    fn compute(&self, column: Column) -> Vec<EntryId> {
        match column {
            Column::Name => name_order(&self.index),
            Column::Path => path_order(&self.index, self.order(Column::Name), self.ranks()),
            Column::Size => {
                keyed_order(&self.index, self.ranks(), |meta| (!meta.is_dir(), meta.size()))
            }
            Column::Modified => keyed_order(&self.index, self.ranks(), Meta::modified),
        }
    }

    pub(crate) const fn index(&self) -> &Index {
        &self.index
    }

    pub(crate) fn new(index: Index) -> Self {
        Self { index, name_ranks: OnceLock::new(), orders: Default::default() }
    }

    pub(crate) fn order(&self, column: Column) -> &[EntryId] {
        self.orders
            .get(column.slot())
            .map_or(&[], |cell| cell.get_or_init(|| self.compute(column)).as_slice())
    }

    fn ranks(&self) -> &[u32] {
        self.name_ranks.get_or_init(|| ranks_of(self.order(Column::Name)))
    }
}

fn keyed_order<K, F>(index: &Index, ranks: &[u32], key: F) -> Vec<EntryId>
where
    K: Ord,
    F: Fn(Meta) -> K + Sync,
{
    let mut ids: Vec<EntryId> = index.ids().collect();
    ids.par_sort_unstable_by_key(|&id| (key(index.meta(id)), rank(ranks, id)));
    ids
}

fn name_order(index: &Index) -> Vec<EntryId> {
    let names = index.names();
    let mut ids: Vec<EntryId> = index.ids().collect();
    ids.par_sort_unstable_by(|&left, &right| {
        names
            .folded(left)
            .cmp(names.folded(right))
            .then_with(|| names.name(left).cmp(names.name(right)))
            .then(left.cmp(&right))
    });
    ids
}

fn parent_raw(index: &Index, id: EntryId) -> u32 {
    index.parent(id).map_or(u32::MAX, EntryId::raw)
}

fn path_order(index: &Index, by_name: &[EntryId], ranks: &[u32]) -> Vec<EntryId> {
    let folders = preorder(index, by_name, ranks);
    let mut ids: Vec<EntryId> = index.ids().collect();
    ids.par_sort_unstable_by_key(|&id| {
        (index.parent(id).map(|parent| rank(&folders, parent)), rank(ranks, id))
    });
    ids
}

fn preorder(index: &Index, by_name: &[EntryId], ranks: &[u32]) -> Vec<u32> {
    let mut children: Vec<EntryId> = index.ids().filter(|&id| index.parent(id).is_some()).collect();
    children.par_sort_unstable_by_key(|&id| (parent_raw(index, id), rank(ranks, id)));
    let mut stack: Vec<EntryId> =
        by_name.iter().rev().copied().filter(|&id| index.parent(id).is_none()).collect();
    let mut sequence = Vec::with_capacity(index.len());
    while let Some(id) = stack.pop() {
        sequence.push(id);
        let first = children.partition_point(|&child| parent_raw(index, child) < id.raw());
        let last = children.partition_point(|&child| parent_raw(index, child) <= id.raw());
        stack.extend(children.get(first..last).unwrap_or_default().iter().rev());
    }
    ranks_of(&sequence)
}

fn rank(ranks: &[u32], id: EntryId) -> u32 {
    ranks.get(id.slot()).copied().unwrap_or(u32::MAX)
}

fn ranks_of(order: &[EntryId]) -> Vec<u32> {
    let mut pairs: Vec<(EntryId, u32)> = order
        .iter()
        .enumerate()
        .map(|(position, &id)| (id, u32::try_from(position).unwrap_or(u32::MAX)))
        .collect();
    pairs.par_sort_unstable_by_key(|&(id, _)| id);
    pairs.into_iter().map(|(_, position)| position).collect()
}
