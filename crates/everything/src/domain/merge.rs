use core::error::Error;
use core::{fmt, mem};
use std::collections::HashMap;

use super::index::{BuildError, EntryId, Index, IndexBuilder, Meta};

#[cfg(test)]
mod tests;

const UNMAPPED: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergeError {
    Build(BuildError),
    Misplaced,
}

impl fmt::Display for MergeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Build(error) => error.fmt(formatter),
            Self::Misplaced => formatter
                .write_str("internal error: a kept folder is not in the folder that lists it"),
        }
    }
}

impl Error for MergeError {}

impl From<BuildError> for MergeError {
    fn from(error: BuildError) -> Self {
        Self::Build(error)
    }
}

#[derive(Debug)]
pub(crate) enum Kind {
    File(Option<EntryId>),
    Kept(EntryId),
    New(Index),
}

#[derive(Debug)]
pub(crate) struct Fresh {
    kind: Kind,
    meta: Meta,
    name: String,
}

impl Fresh {
    pub(crate) fn new(name: &str, meta: Meta, kind: Kind) -> Self {
        Self { kind, meta, name: name.to_owned() }
    }
}

#[derive(Debug)]
pub(crate) struct Relisted {
    children: Vec<Fresh>,
    folder: EntryId,
    meta: Meta,
}

impl Relisted {
    pub(crate) const fn new(folder: EntryId, meta: Meta, children: Vec<Fresh>) -> Self {
        Self { children, folder, meta }
    }
}

#[derive(Debug)]
pub(crate) struct Renumbering(Vec<u32>);

impl Renumbering {
    pub(crate) fn get(&self, old: EntryId) -> Option<EntryId> {
        lookup(&self.0, old)
    }
}

enum Parent {
    Dropped,
    Root,
    Under(EntryId),
}

struct Merger<'old> {
    builder: IndexBuilder,
    fresh: HashMap<EntryId, (Meta, Vec<Fresh>)>,
    mapped: Vec<u32>,
    old: &'old Index,
}

impl Merger<'_> {
    fn graft(&mut self, subtree: &Index, top: EntryId) -> Result<(), MergeError> {
        let mut placed = Vec::with_capacity(subtree.len());
        for id in subtree.ids() {
            let new = match subtree.parent(id) {
                None => top,
                Some(parent) => {
                    let above =
                        placed.get(parent.slot()).copied().ok_or(BuildError::UnknownParent)?;
                    self.builder.push_copy(Some(above), (subtree, id), subtree.meta(id))?
                }
            };
            placed.push(new);
        }
        Ok(())
    }

    fn map(&mut self, old: EntryId, new: EntryId) {
        self.mapped.get_mut(old.slot()).into_iter().for_each(|slot| *slot = new.raw());
    }

    fn parent_of(&self, id: EntryId) -> Parent {
        match self.old.parent(id) {
            None => Parent::Root,
            Some(parent) if self.fresh.contains_key(&parent) => Parent::Dropped,
            Some(parent) => lookup(&self.mapped, parent).map_or(Parent::Dropped, Parent::Under),
        }
    }

    fn place(
        &mut self,
        folder: (EntryId, EntryId),
        child: Fresh,
    ) -> Result<Option<(EntryId, EntryId)>, MergeError> {
        let (old_folder, new_folder) = folder;
        let placed = self.builder.push(Some(new_folder), &child.name, child.meta)?;
        let old = self.old;
        let within = |id: EntryId| old.parent(id) == Some(old_folder);
        match child.kind {
            Kind::File(previous) => {
                let same = previous.filter(|&id| within(id) && !old.meta(id).is_dir());
                if let Some(id) = same {
                    self.map(id, placed);
                }
                Ok(None)
            }
            Kind::Kept(previous) if within(previous) && old.meta(previous).is_dir() => {
                self.map(previous, placed);
                Ok(Some((previous, placed)))
            }
            Kind::Kept(_) => Err(MergeError::Misplaced),
            Kind::New(subtree) => self.graft(&subtree, placed).map(|()| None),
        }
    }

    fn place_fresh(&mut self, old_folder: EntryId, new_folder: EntryId) -> Result<(), MergeError> {
        let mut pending = vec![(old_folder, new_folder)];
        while let Some(folder) = pending.pop() {
            let listed = self.fresh.get_mut(&folder.0).map(|entry| mem::take(&mut entry.1));
            for child in listed.unwrap_or_default() {
                pending.extend(self.place(folder, child)?);
            }
        }
        Ok(())
    }

    fn run(mut self) -> Result<(Index, Renumbering), MergeError> {
        for id in self.old.ids() {
            let parent = match self.parent_of(id) {
                Parent::Dropped => continue,
                Parent::Root => None,
                Parent::Under(folder) => Some(folder),
            };
            let meta = self.fresh.get(&id).map_or_else(|| self.old.meta(id), |entry| entry.0);
            let placed = self.builder.push_copy(parent, (self.old, id), meta)?;
            self.map(id, placed);
            self.place_fresh(id, placed)?;
        }
        Ok((self.builder.finish(), Renumbering(self.mapped)))
    }
}

fn lookup(mapped: &[u32], old: EntryId) -> Option<EntryId> {
    mapped.get(old.slot()).copied().filter(|&raw| raw != UNMAPPED).map(EntryId::from_raw)
}

pub(crate) fn merged(
    old: &Index,
    relisted: Vec<Relisted>,
    limit: u32,
) -> Result<(Index, Renumbering), MergeError> {
    let fresh = relisted.into_iter().map(|update| (update.folder, (update.meta, update.children)));
    let mapped = vec![UNMAPPED; old.len()];
    let mut builder = IndexBuilder::new(limit);
    builder.reserve_like(old);
    Merger { builder, fresh: fresh.collect(), mapped, old }.run()
}
