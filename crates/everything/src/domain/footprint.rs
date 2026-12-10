use alloc::collections::BTreeMap;
use core::cmp::Reverse;
use core::iter;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::index::EntryId;
use super::snapshot::Snapshot;

#[cfg(test)]
mod tests;

// How many of the listed files directly inside a folder are kept to be shown on their own: the
// largest. The rest of them only add to the folder's weight.
pub(crate) const LARGEST_FILES: usize = 24;
// What a listed folder adds to itself: one entry, and no bytes of its own.
const OWN: Weight = Weight { bytes: 0, entries: 1 };

// How entries are weighed: by their sizes, or by how many there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Measure {
    Bytes,
    Entries,
}

// What listed rows weigh: their sizes and how many there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Weight {
    bytes: u64,
    entries: u64,
}

impl Weight {
    pub(crate) const fn by(self, measure: Measure) -> u64 {
        match measure {
            Measure::Bytes => self.bytes,
            Measure::Entries => self.entries,
        }
    }

    pub(crate) const fn bytes(self) -> u64 {
        self.bytes
    }

    pub(crate) const fn entries(self) -> u64 {
        self.entries
    }

    pub(crate) const fn minus(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_sub(other.bytes),
            entries: self.entries.saturating_sub(other.entries),
        }
    }

    #[cfg(test)]
    pub(crate) const fn new(bytes: u64, entries: u64) -> Self {
        Self { bytes, entries }
    }

    pub(crate) const fn plus(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_add(other.bytes),
            entries: self.entries.saturating_add(other.entries),
        }
    }
}

// The listed files directly in a folder: what they weigh, and the largest of them, largest first.
#[derive(Debug, Default)]
struct Direct {
    files: Vec<(u64, EntryId)>,
    weight: Weight,
}

impl Direct {
    fn file(&mut self, id: EntryId, bytes: u64) {
        self.weight = self.weight.plus(Weight { bytes, entries: 1 });
        if self.files.len() == LARGEST_FILES
            && self.files.last().is_some_and(|&(least, _)| least >= bytes)
        {
            return;
        }
        let place = self.files.partition_point(|&(held, _)| held >= bytes);
        self.files.insert(place, (bytes, id));
        self.files.truncate(LARGEST_FILES);
    }
}

// What lies directly in a folder, its folders and its largest files, heaviest first by size and by
// count, so that a frame takes the heaviest without sorting.
#[derive(Debug, Default)]
struct Children {
    by_bytes: Vec<EntryId>,
    by_entries: Vec<EntryId>,
}

impl Children {
    fn sorted(mut weighed: Vec<(EntryId, Weight)>) -> Self {
        weighed.sort_by_key(|&(id, weight)| (Reverse(weight.bytes), id));
        let by_bytes = weighed.iter().map(|&(id, _)| id).collect();
        weighed.sort_by_key(|&(id, weight)| (Reverse(weight.entries), id));
        let by_entries = weighed.iter().map(|&(id, _)| id).collect();
        Self { by_bytes, by_entries }
    }
}

// How the listed rows spread over the folders that hold them; None stands for above the indexed
// folders.
#[derive(Debug, Default)]
pub(crate) struct Footprint {
    children: HashMap<Option<EntryId>, Children>,
    listed: HashSet<EntryId>,
    top: Weight,
    totals: HashMap<EntryId, Weight>,
}

impl Footprint {
    // Adds what lies below a folder to it, to be passed on to its parent in turn, or to the top.
    fn add(
        &mut self,
        pending: &mut BTreeMap<EntryId, Weight>,
        folder: Option<EntryId>,
        weight: Weight,
    ) {
        match folder {
            Some(within) => {
                let total = pending.entry(within).or_default();
                *total = total.plus(weight);
            }
            None => self.top = self.top.plus(weight),
        }
    }

    // What lies directly in a folder and holds listed rows, heaviest first by the measure.
    pub(crate) fn children(&self, folder: Option<EntryId>, measure: Measure) -> &[EntryId] {
        self.children.get(&folder).map_or(&[], |children| match measure {
            Measure::Bytes => &children.by_bytes,
            Measure::Entries => &children.by_entries,
        })
    }

    // What the listed rows below a folder weigh, without the folder itself; below None, all of them.
    pub(crate) fn inside(&self, snapshot: &Snapshot, folder: Option<EntryId>) -> Weight {
        let Some(within) = folder else { return self.top };
        let own = if self.listed.contains(&within) { OWN } else { Weight::default() };
        self.weight(snapshot, within).minus(own)
    }

    // Each listed row is first added to the folder that holds it, at one step a row; then each
    // folder, deepest id first, passes its total to its parent, which a snapshot always gives a
    // lower id. So every folder is visited once, however many rows lie below it.
    pub(crate) fn of(snapshot: &Snapshot, rows: &[EntryId]) -> Self {
        let mut footprint = Self::default();
        let mut pending: BTreeMap<EntryId, Weight> = BTreeMap::new();
        let mut direct: HashMap<Option<EntryId>, Direct> = HashMap::new();
        let mut holders: Vec<Option<EntryId>> = Vec::new();
        for &row in rows {
            let meta = snapshot.meta(row);
            if meta.is_dir() {
                let own = pending.entry(row).or_default();
                *own = own.plus(OWN);
                let _new: bool = footprint.listed.insert(row);
            } else {
                let holder = snapshot.parent(row);
                let files = direct.entry(holder).or_insert_with(|| {
                    holders.push(holder);
                    Direct::default()
                });
                files.file(row, meta.size());
            }
        }
        let mut weighed: BTreeMap<Option<EntryId>, Vec<(EntryId, Weight)>> = BTreeMap::new();
        let held = holders.into_iter().filter_map(|holder| Some((holder, direct.remove(&holder)?)));
        for (holder, files) in held {
            footprint.add(&mut pending, holder, files.weight);
            let largest = files.files.iter().map(|&(bytes, id)| (id, Weight { bytes, entries: 1 }));
            weighed.entry(holder).or_default().extend(largest);
        }
        while let Some((folder, total)) = pending.pop_last() {
            let _previous: Option<Weight> = footprint.totals.insert(folder, total);
            let parent = snapshot.parent(folder);
            footprint.add(&mut pending, parent, total);
            weighed.entry(parent).or_default().push((folder, total));
        }
        footprint.children = weighed
            .into_iter()
            .map(|(parent, listed)| (parent, Children::sorted(listed)))
            .collect();
        footprint
    }

    // What the listed rows at or below a folder weigh, or what a listed file weighs.
    pub(crate) fn weight(&self, snapshot: &Snapshot, id: EntryId) -> Weight {
        self.totals.get(&id).copied().unwrap_or_else(|| {
            let meta = snapshot.meta(id);
            if meta.is_dir() {
                Weight::default()
            } else {
                Weight { bytes: meta.size(), entries: 1 }
            }
        })
    }
}

// The row a tile of the entry leads to: the entry's own when it is listed, else the first listed row
// inside it.
pub(crate) fn landing(snapshot: &Snapshot, rows: &[EntryId], target: EntryId) -> Option<usize> {
    let inside = |row: EntryId| {
        iter::successors(snapshot.parent(row), |&folder| snapshot.parent(folder))
            .any(|folder| folder == target)
    };
    rows.iter().position(|&row| row == target).or_else(|| rows.iter().position(|&row| inside(row)))
}
