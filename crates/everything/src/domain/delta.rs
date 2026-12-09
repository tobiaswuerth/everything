use std::collections::HashMap;

use super::index::{BuildError, EntryId, Index, IndexBuilder, Meta, widen};

#[cfg(test)]
mod tests;

const WORD_BITS: usize = 64;

#[derive(Clone, Debug, Default)]
pub(crate) struct Bits(Vec<u64>);

impl Bits {
    pub(crate) fn contains(&self, slot: usize) -> bool {
        let (word, mask) = position(slot);
        self.0.get(word).is_some_and(|bits| bits & mask != 0)
    }

    pub(crate) fn count(&self) -> usize {
        self.0.iter().map(|bits| widen(bits.count_ones())).sum()
    }

    pub(crate) fn insert(&mut self, slot: usize) {
        let (word, mask) = position(slot);
        if self.0.len() <= word {
            self.0.resize(word.saturating_add(1), 0);
        }
        self.0.get_mut(word).into_iter().for_each(|bits| *bits |= mask);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Added {
    children: HashMap<EntryId, Vec<EntryId>>,
    entries: IndexBuilder,
    first: u32,
    parents: Vec<EntryId>,
}

impl Added {
    pub(crate) fn add(
        &mut self,
        parent: EntryId,
        name: &str,
        meta: Meta,
    ) -> Result<EntryId, BuildError> {
        let local = self.entries.push(None, name, meta)?;
        let id = EntryId::from_raw(self.first.checked_add(local.raw()).ok_or(BuildError::Full)?);
        self.parents.push(parent);
        self.children.entry(parent).or_default().push(id);
        Ok(id)
    }

    pub(crate) fn children(&self, folder: EntryId) -> &[EntryId] {
        self.children.get(&folder).map_or(&[], Vec::as_slice)
    }

    pub(crate) const fn index(&self) -> &Index {
        self.entries.index()
    }

    pub(crate) fn local(&self, id: EntryId) -> Option<EntryId> {
        id.raw().checked_sub(self.first).map(EntryId::from_raw)
    }

    pub(crate) fn parent(&self, id: EntryId) -> Option<EntryId> {
        let local = self.local(id)?;
        self.parents.get(local.slot()).copied()
    }

    pub(crate) const fn unified(&self, local: EntryId) -> EntryId {
        EntryId::from_raw(self.first.saturating_add(local.raw()))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Delta {
    added: Added,
    gone: Bits,
    metas: HashMap<EntryId, Meta>,
}

impl Delta {
    pub(crate) const fn added(&self) -> &Added {
        &self.added
    }

    pub(crate) const fn added_mut(&mut self) -> &mut Added {
        &mut self.added
    }

    pub(crate) fn is_gone(&self, id: EntryId) -> bool {
        self.gone.contains(id.slot())
    }

    pub(crate) fn meta(&self, id: EntryId) -> Option<Meta> {
        self.metas.get(&id).copied()
    }

    pub(crate) fn new(first: u32, limit: u32) -> Self {
        let added = Added {
            children: HashMap::new(),
            entries: IndexBuilder::new(limit),
            first,
            parents: Vec::new(),
        };
        Self { added, gone: Bits::default(), metas: HashMap::new() }
    }

    pub(crate) fn remove(&mut self, id: EntryId) {
        self.gone.insert(id.slot());
    }

    pub(crate) fn set_meta(&mut self, id: EntryId, meta: Meta) {
        let _previous: Option<Meta> = self.metas.insert(id, meta);
    }

    pub(crate) fn size(&self) -> usize {
        self.added.index().len().saturating_add(self.gone.count()).saturating_add(self.metas.len())
    }
}

fn position(slot: usize) -> (usize, u64) {
    let bit = u32::try_from(slot.rem_euclid(WORD_BITS)).unwrap_or_default();
    (slot.div_euclid(WORD_BITS), 1_u64.wrapping_shl(bit))
}
