use alloc::collections::BTreeSet;

use crate::domain::index::EntryId;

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
    generation: u64,
    ids: BTreeSet<EntryId>,
}

impl Selection {
    pub(crate) fn click(&mut self, id: EntryId, pick: Pick, rows: &[EntryId]) {
        match pick {
            Pick::Only => {
                self.ids = BTreeSet::from([id]);
                self.anchor = Some(id);
            }
            Pick::Toggle => {
                if !self.ids.remove(&id) {
                    let _inserted = self.ids.insert(id);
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
        self.ids.contains(&id)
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
        rows.iter().copied().filter(|id| self.ids.contains(id)).collect()
    }

    pub(crate) fn sync(&mut self, generation: u64) {
        if generation != self.generation {
            *self = Self { generation, ..Self::default() };
        }
    }
}

fn between(rows: &[EntryId], from: EntryId, to: EntryId) -> BTreeSet<EntryId> {
    let start = rows.iter().position(|&id| id == from);
    let end = rows.iter().position(|&id| id == to);
    match (start, end) {
        (Some(first), Some(last)) => rows
            .get(first.min(last)..=first.max(last))
            .unwrap_or_default()
            .iter()
            .copied()
            .collect(),
        _ => BTreeSet::from([to]),
    }
}
