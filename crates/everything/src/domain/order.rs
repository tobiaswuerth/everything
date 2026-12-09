use std::sync::OnceLock;

use rayon::slice::ParallelSliceMut as _;
use serde::{Deserialize, Serialize};

use super::index::{EntryId, Index, Meta};
use super::sort::sorted_by_key;
use super::tree::Tree;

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
    levels: OnceLock<Vec<Vec<EntryId>>>,
    name_ranks: OnceLock<Vec<u32>>,
    orders: [OnceLock<Vec<EntryId>>; 4],
    tree: OnceLock<Tree>,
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

    pub(crate) fn levels(&self) -> &[Vec<EntryId>] {
        self.levels.get_or_init(|| self.tree().levels(&self.index))
    }

    pub(crate) fn new(index: Index) -> Self {
        Self {
            index,
            levels: OnceLock::new(),
            name_ranks: OnceLock::new(),
            orders: Default::default(),
            tree: OnceLock::new(),
        }
    }

    pub(crate) fn order(&self, column: Column) -> &[EntryId] {
        self.orders
            .get(column.slot())
            .map_or(&[], |cell| cell.get_or_init(|| self.compute(column)).as_slice())
    }

    pub(crate) fn prepared(index: Index) -> Self {
        let catalog = Self::new(index);
        for column in Column::ALL {
            let _sorted = catalog.order(column);
        }
        let _levels = catalog.levels();
        catalog
    }

    fn ranks(&self) -> &[u32] {
        self.name_ranks.get_or_init(|| ranks_of(self.order(Column::Name)))
    }

    pub(crate) fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| Tree::new(&self.index))
    }
}

fn keyed_order<K, F>(index: &Index, ranks: &[u32], key: F) -> Vec<EntryId>
where
    K: Ord + Send,
    F: Fn(Meta) -> K + Sync,
{
    sorted_by_key(index.ids().collect(), |id| (key(index.meta(id)), rank(ranks, id)))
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

fn path_order(index: &Index, by_name: &[EntryId], ranks: &[u32]) -> Vec<EntryId> {
    let folders = preorder(index, by_name);
    sorted_by_key(index.ids().collect(), |id| {
        (index.parent(id).map(|parent| rank(&folders, parent)), rank(ranks, id))
    })
}

fn preorder(index: &Index, by_name: &[EntryId]) -> Vec<u32> {
    let tree = Tree::ordered(index, by_name.iter().copied());
    let mut stack: Vec<EntryId> = tree.roots().iter().rev().copied().collect();
    let mut sequence = Vec::with_capacity(index.len());
    while let Some(id) = stack.pop() {
        sequence.push(id);
        stack.extend(tree.children(id).iter().rev());
    }
    ranks_of(&sequence)
}

fn rank(ranks: &[u32], id: EntryId) -> u32 {
    ranks.get(id.slot()).copied().unwrap_or(u32::MAX)
}

fn ranks_of(order: &[EntryId]) -> Vec<u32> {
    let mut ranks = vec![u32::MAX; order.len()];
    for (position, &id) in order.iter().enumerate() {
        let rank = u32::try_from(position).unwrap_or(u32::MAX);
        ranks.get_mut(id.slot()).into_iter().for_each(|slot| *slot = rank);
    }
    ranks
}
