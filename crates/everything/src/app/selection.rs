use rayon::iter::{
    IndexedParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _,
};

use crate::domain::bits::Bits;
use crate::domain::index::EntryId;
use crate::domain::merge::Renumbering;
use crate::domain::snapshot::{Locator, Snapshot, named};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Only,
    Range,
    Toggle,
}

#[derive(Debug, Default)]
pub(crate) struct Selection {
    anchor: Option<EntryId>,
    ids: Bits,
    picked: Option<EntryId>,
}

impl Selection {
    pub(crate) fn click(&mut self, id: EntryId, pick: Pick, rows: &[EntryId]) {
        self.picked = Some(id);
        match pick {
            Pick::Only => {
                self.ids = only(id);
                self.anchor = Some(id);
            }
            Pick::Toggle => {
                if self.contains(id) {
                    self.ids.remove(id.slot());
                } else {
                    self.ids.insert(id.slot());
                }
                self.anchor = Some(id);
            }
            Pick::Range => {
                let anchor = self.anchor.unwrap_or(id);
                self.ids = between(rows, anchor, id);
                self.anchor = Some(anchor);
            }
        }
    }

    pub(crate) fn contains(&self, id: EntryId) -> bool {
        self.ids.contains(id.slot())
    }

    pub(crate) fn ensure(&mut self, id: EntryId, rows: &[EntryId]) {
        if !self.contains(id) {
            self.click(id, Pick::Only, rows);
        }
    }

    pub(crate) fn ordered(&self, rows: &[EntryId]) -> Vec<EntryId> {
        if self.ids.is_empty() {
            return Vec::new();
        }
        rows.par_iter().copied().filter(|&id| self.contains(id)).collect()
    }

    // The entry the last click picked: the second click of a double-click opens only that one, as
    // the list may have changed between the two clicks.
    pub(crate) const fn picked(&self) -> Option<EntryId> {
        self.picked
    }

    // Carries the selection to a fresh index by path: an entry still there stays selected.
    pub(crate) fn relocate(&mut self, old: &Snapshot, new: &Snapshot) {
        let mut locator = Locator::listing(new, named);
        self.remap(|id| {
            let path = old.path(id);
            locator.locate(&path).filter(|&found| new.path(found) == path)
        });
    }

    // Moves the selection to where each entry is now, dropping those that are gone.
    fn remap(&mut self, mut moved: impl FnMut(EntryId) -> Option<EntryId>) {
        let mut ids = Bits::default();
        let old =
            self.ids.ones().filter_map(|slot| u32::try_from(slot).ok()).map(EntryId::from_raw);
        old.filter_map(&mut moved).for_each(|id| ids.insert(id.slot()));
        self.ids = ids;
        self.anchor = self.anchor.and_then(&mut moved);
        self.picked = self.picked.and_then(&mut moved);
    }

    pub(crate) fn renumber(&mut self, renumbering: &Renumbering) {
        self.remap(|id| renumbering.get(id));
    }
}

fn between(rows: &[EntryId], from: EntryId, to: EntryId) -> Bits {
    let start = rows.par_iter().position_any(|&id| id == from);
    let end = rows.par_iter().position_any(|&id| id == to);
    let (Some(first), Some(last)) = (start, end) else { return only(to) };
    let mut bits = Bits::default();
    let range = rows.get(first.min(last)..=first.max(last)).unwrap_or_default();
    for id in range {
        bits.insert(id.slot());
    }
    bits
}

fn only(id: EntryId) -> Bits {
    let mut bits = Bits::default();
    bits.insert(id.slot());
    bits
}
