use std::sync::OnceLock;

use rayon::slice::ParallelSliceMut as _;
use serde::{Deserialize, Serialize};

use super::index::{EntryId, Index, Meta};
use super::sort::sorted_by_key;
use super::tree::Tree;

#[cfg(test)]
mod tests;

// The latest time a date can show in any time zone: 9999-12-30 22:00 UTC.
const LATEST: i64 = 253_402_207_200;
// Windows' zero time, 1601-01-01 UTC, in seconds from 1970.
const ZERO_TIME: i64 = -11_644_473_600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Column {
    Created,
    Modified,
    Name,
    Path,
    Size,
    // Whether a folder could be read: those that could not are listed first. The catalog sorts it as
    // Name; the results put the folders the scan could not read first.
    Status,
    Type,
}

impl Column {
    pub(crate) const ALL: [Self; 7] = [
        Self::Name,
        Self::Path,
        Self::Size,
        Self::Modified,
        Self::Created,
        Self::Type,
        Self::Status,
    ];
    // The columns shown until the layout says otherwise.
    pub(crate) const SHOWN: [Self; 4] = [Self::Name, Self::Path, Self::Size, Self::Modified];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Path => "Path",
            Self::Size => "Size",
            Self::Modified => "Date Modified",
            Self::Created => "Date Created",
            Self::Type => "Type",
            Self::Status => "Status",
        }
    }

    const fn slot(self) -> usize {
        match self {
            Self::Name | Self::Status => 0,
            Self::Path => 1,
            Self::Size => 2,
            Self::Modified => 3,
            Self::Created => 4,
            Self::Type => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MetaKey {
    Created(When),
    Modified(When),
    Size { file: bool, size: u64 },
    Unsorted,
}

impl MetaKey {
    // Whether the entry has no date in the column sorted by: such entries come last.
    pub(crate) const fn undated(self) -> bool {
        matches!(self, Self::Created(When::Unknown) | Self::Modified(When::Unknown))
    }
}

// A time as it sorts: the times known in order, then the times that mean no date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum When {
    At(i64),
    Unknown,
}

impl When {
    const fn of(seconds: i64) -> Self {
        if dated(seconds) { Self::At(seconds) } else { Self::Unknown }
    }
}

// Compared field by field: the folded name, then the exact name, then the id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NameKey<'names>(&'names str, &'names str, EntryId);

impl<'names> NameKey<'names> {
    pub(crate) const fn new(folded: &'names str, name: &'names str, id: EntryId) -> Self {
        Self(folded, name, id)
    }
}

#[derive(Debug)]
pub(crate) struct Catalog {
    index: Index,
    levels: OnceLock<Vec<Vec<EntryId>>>,
    name_ranks: OnceLock<Vec<u32>>,
    orders: [OnceLock<Vec<EntryId>>; 6],
    tree: OnceLock<Tree>,
}

impl Catalog {
    fn compute(&self, column: Column) -> Vec<EntryId> {
        match column {
            Column::Name | Column::Status => name_order(&self.index),
            Column::Path => path_order(&self.index, self.order(Column::Name), self.ranks()),
            Column::Size | Column::Modified | Column::Created => {
                keyed_order(&self.index, self.ranks(), |meta| meta_key(column, meta))
            }
            Column::Type => type_order(&self.index, self.ranks()),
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

// The order a click on a column's header asks for: the other way round when the list is sorted by
// that column already, ascending otherwise.
pub(crate) fn clicked(
    (sorted_by, direction): (Column, Direction),
    column: Column,
) -> (Column, Direction) {
    let next = if column == sorted_by { direction.reversed() } else { Direction::Ascending };
    (column, next)
}

fn keyed_order<K, F>(index: &Index, ranks: &[u32], key: F) -> Vec<EntryId>
where
    K: Ord + Send,
    F: Fn(Meta) -> K + Sync,
{
    sorted_by_key(index.ids().collect(), |id| (key(index.meta(id)), rank(ranks, id)))
}

// Whether a time read from a listing is a date: not 0, which this index writes where none is
// known, nor Windows' zero time of 1601 that a listing reports for a time never set, nor one past
// the year 9999, which no date can show.
pub(crate) const fn dated(seconds: i64) -> bool {
    ZERO_TIME < seconds && seconds != 0 && seconds <= LATEST
}

pub(crate) const fn meta_key(column: Column, meta: Meta) -> MetaKey {
    match column {
        Column::Name | Column::Path | Column::Status | Column::Type => MetaKey::Unsorted,
        Column::Size => MetaKey::Size { file: !meta.is_dir(), size: meta.size() },
        Column::Modified => MetaKey::Modified(When::of(meta.modified())),
        Column::Created => MetaKey::Created(When::of(meta.created())),
    }
}

fn name_order(index: &Index) -> Vec<EntryId> {
    let names = index.names();
    let mut ids: Vec<EntryId> = index.ids().collect();
    ids.par_sort_unstable_by_key(|&id| NameKey::new(names.folded(id), names.name(id), id));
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

// Folders first, then files without an extension, then files by their extension, each by name.
fn type_order(index: &Index, ranks: &[u32]) -> Vec<EntryId> {
    let key = |id: EntryId| {
        let (kind, found) = type_key(index.names().folded(id), index.meta(id).is_dir());
        (kind, found, rank(ranks, id))
    };
    sorted_by_key(index.ids().collect(), key)
}

// What a sort by type compares before the name: folders first, then files without an extension,
// then files by their extension.
pub(crate) fn type_key(folded: &str, is_dir: bool) -> (u8, &str) {
    match extension(folded) {
        _ if is_dir => (0, ""),
        None => (1, ""),
        Some(found) => (2, found),
    }
}

// What follows a name's last dot, as Windows reads a file's type; None where nothing does.
pub(crate) fn extension(name: &str) -> Option<&str> {
    name.rsplit_once('.').map(|(_, after)| after).filter(|after| !after.is_empty())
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
