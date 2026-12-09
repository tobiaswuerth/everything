use std::collections::HashMap;

use super::bits::Bits;
use super::index::{BuildError, EntryId, Index, IndexBuilder, Meta, widen};

#[cfg(test)]
mod tests;

const UNMAPPED: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub(crate) struct Added {
    children: HashMap<EntryId, Vec<EntryId>>,
    entries: IndexBuilder,
    first: u32,
    limit: u32,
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

    pub(crate) const fn first(&self) -> u32 {
        self.first
    }

    pub(crate) const fn index(&self) -> &Index {
        self.entries.index()
    }

    pub(crate) fn local(&self, id: EntryId) -> Option<EntryId> {
        id.raw().checked_sub(self.first).map(EntryId::from_raw)
    }

    fn new(first: u32, limit: u32) -> Self {
        Self {
            children: HashMap::new(),
            entries: IndexBuilder::new(limit),
            first,
            limit,
            parents: Vec::new(),
        }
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
    dead: usize,
    gone: Bits,
    metas: HashMap<EntryId, Meta>,
    moved: Bits,
    removed: usize,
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

    pub(crate) const fn moved(&self) -> &Bits {
        &self.moved
    }

    pub(crate) fn new(first: u32, limit: u32) -> Self {
        Self {
            added: Added::new(first, limit),
            dead: 0,
            gone: Bits::default(),
            metas: HashMap::new(),
            moved: Bits::default(),
            removed: 0,
        }
    }

    pub(crate) fn purged(&self) -> Result<(Self, Vec<u32>), BuildError> {
        let first = self.added.first;
        let mut next = Self::new(first, self.added.limit);
        next.gone = self.gone.below(widen(first));
        next.metas = self
            .metas
            .iter()
            .filter(|&(id, _)| id.raw() < first)
            .map(|(&id, &meta)| (id, meta))
            .collect();
        next.moved = self.moved.clone();
        next.removed = self.removed;
        let mapped = copy_live(self, &mut next)?;
        Ok((next, mapped))
    }

    pub(crate) fn remove(&mut self, id: EntryId) {
        if self.is_gone(id) {
            return;
        }
        self.gone.insert(id.slot());
        if self.added.local(id).is_some() {
            self.dead = self.dead.saturating_add(1);
        } else {
            self.removed = self.removed.saturating_add(1);
        }
    }

    pub(crate) fn set_meta(&mut self, id: EntryId, meta: Meta) {
        let _previous: Option<Meta> = self.metas.insert(id, meta);
        if self.added.local(id).is_none() {
            self.moved.insert(id.slot());
        }
    }

    pub(crate) fn sizes(&self) -> (usize, usize) {
        let added = self.added.index().len().saturating_sub(self.dead);
        (added.saturating_add(self.removed).saturating_add(self.moved.count()), self.dead)
    }
}

fn copy_live(delta: &Delta, next: &mut Delta) -> Result<Vec<u32>, BuildError> {
    let index = delta.added.index();
    let mut mapped = vec![UNMAPPED; index.len()];
    for local in index.ids().filter(|&local| !delta.is_gone(delta.added.unified(local))) {
        let listed =
            delta.added.parents.get(local.slot()).copied().ok_or(BuildError::UnknownParent)?;
        let parent = match delta.added.local(listed) {
            None => listed,
            Some(above) => mapped
                .get(above.slot())
                .copied()
                .map(EntryId::from_raw)
                .ok_or(BuildError::UnknownParent)?,
        };
        let placed = next.added.add(parent, index.name(local), index.meta(local))?;
        delta
            .meta(delta.added.unified(local))
            .into_iter()
            .for_each(|meta| next.set_meta(placed, meta));
        mapped.get_mut(local.slot()).into_iter().for_each(|slot| *slot = placed.raw());
    }
    Ok(mapped)
}
