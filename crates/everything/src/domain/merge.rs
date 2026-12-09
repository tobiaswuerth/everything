use alloc::sync::Arc;
use core::error::Error;
use core::fmt;
use std::collections::HashSet;

use super::index::{BuildError, EntryId, Index, IndexBuilder, Meta};
use super::order::Catalog;
use super::snapshot::{Snapshot, children};

#[cfg(test)]
mod tests;

const MIN_COMPACTION: usize = 256;
const MIN_PURGE: usize = 4_096;
const MAIN_SHARE: usize = 64;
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
pub(crate) struct Renumbering {
    kept_below: u32,
    mapped: Vec<u32>,
}

impl Renumbering {
    pub(crate) fn get(&self, old: EntryId) -> Option<EntryId> {
        old.raw()
            .checked_sub(self.kept_below)
            .map_or(Some(old), |offset| lookup(&self.mapped, EntryId::from_raw(offset)))
    }
}

fn apply(next: &mut Snapshot, update: Relisted) -> Result<(), MergeError> {
    let folder = update.folder;
    if !next.alive(folder) || !next.meta(folder).is_dir() {
        return Ok(());
    }
    set_meta(next, folder, update.meta);
    let current: HashSet<EntryId> = children(next, folder).into_iter().collect();
    let mut kept = HashSet::new();
    for child in update.children {
        kept.extend(place(next, folder, &current, child)?);
    }
    for &gone in current.difference(&kept) {
        remove_subtree(next, gone);
    }
    Ok(())
}

pub(crate) fn compacted(
    snapshot: &Snapshot,
    limit: u32,
) -> Result<(Index, Renumbering), MergeError> {
    let main = snapshot.main().index();
    let added = snapshot.delta().added();
    let total = main.len().saturating_add(added.index().len());
    let mut mapped = vec![UNMAPPED; total];
    let mut builder = IndexBuilder::new(limit);
    builder.reserve_like(main);
    let ids = main.ids().chain(added.index().ids().map(|local| added.unified(local)));
    for id in ids.filter(|&id| snapshot.alive(id)) {
        let parent = match snapshot.parent(id) {
            None => None,
            Some(folder) => Some(lookup(&mapped, folder).ok_or(BuildError::UnknownParent)?),
        };
        let source = added.local(id).map_or((main, id), |local| (added.index(), local));
        let placed = builder.push_copy(parent, source, snapshot.meta(id))?;
        mapped.get_mut(id.slot()).into_iter().for_each(|slot| *slot = placed.raw());
    }
    Ok((builder.finish(), Renumbering { kept_below: 0, mapped }))
}

fn graft(
    next: &mut Snapshot,
    folder: EntryId,
    top: (&str, Meta),
    subtree: &Index,
) -> Result<(), MergeError> {
    let mut placed = Vec::with_capacity(subtree.len());
    for id in subtree.ids() {
        let (parent, name, meta) = match subtree.parent(id) {
            None => (folder, top.0, top.1),
            Some(above) => {
                let parent = placed.get(above.slot()).copied().ok_or(BuildError::UnknownParent)?;
                (parent, subtree.name(id), subtree.meta(id))
            }
        };
        placed.push(next.delta_mut().added_mut().add(parent, name, meta)?);
    }
    Ok(())
}

fn lookup(mapped: &[u32], old: EntryId) -> Option<EntryId> {
    mapped.get(old.slot()).copied().filter(|&raw| raw != UNMAPPED).map(EntryId::from_raw)
}

pub(crate) fn live(
    snapshot: &Snapshot,
    relisted: Vec<Relisted>,
    limit: u32,
) -> Result<(Snapshot, Option<Renumbering>), MergeError> {
    settled(updated(snapshot, relisted)?, limit)
}

pub(crate) fn needs_compaction(snapshot: &Snapshot) -> bool {
    let share = snapshot.main().index().len().div_euclid(MAIN_SHARE);
    snapshot.delta().sizes().0 > share.max(MIN_COMPACTION)
}

fn place(
    next: &mut Snapshot,
    folder: EntryId,
    current: &HashSet<EntryId>,
    child: Fresh,
) -> Result<Option<EntryId>, MergeError> {
    let known =
        |id: EntryId, is_dir: bool| current.contains(&id) && next.meta(id).is_dir() == is_dir;
    let leaf = |id: EntryId| children(next, id).is_empty();
    match child.kind {
        Kind::File(Some(previous)) if known(previous, child.meta.is_dir()) && leaf(previous) => {
            set_meta(next, previous, child.meta);
            Ok(Some(previous))
        }
        Kind::File(_) => {
            let _added = next.delta_mut().added_mut().add(folder, &child.name, child.meta)?;
            Ok(None)
        }
        Kind::Kept(previous) if known(previous, true) => {
            set_meta(next, previous, child.meta);
            Ok(Some(previous))
        }
        Kind::Kept(_) => Err(MergeError::Misplaced),
        Kind::New(subtree) => {
            graft(next, folder, (&child.name, child.meta), &subtree).map(|()| None)
        }
    }
}

fn remove_subtree(next: &mut Snapshot, top: EntryId) {
    let mut pending = vec![top];
    while let Some(id) = pending.pop() {
        pending.extend(children(next, id));
        next.delta_mut().remove(id);
    }
}

pub(crate) fn purged(snapshot: Snapshot) -> Result<(Snapshot, Renumbering), MergeError> {
    let (delta, mapped) = snapshot.delta().purged()?;
    let kept_below = snapshot.delta().added().first();
    let mut clean = snapshot;
    *clean.delta_mut() = delta;
    Ok((clean, Renumbering { kept_below, mapped }))
}

pub(crate) fn settled(
    next: Snapshot,
    limit: u32,
) -> Result<(Snapshot, Option<Renumbering>), MergeError> {
    if needs_compaction(&next) {
        let (index, renumbering) = compacted(&next, limit)?;
        return Ok((Snapshot::new(Arc::new(Catalog::prepared(index)), limit), Some(renumbering)));
    }
    if next.delta().sizes().1 < MIN_PURGE {
        return Ok((next, None));
    }
    purged(next).map(|(clean, renumbering)| (clean, Some(renumbering)))
}

fn set_meta(next: &mut Snapshot, id: EntryId, meta: Meta) {
    if next.meta(id) != meta {
        next.delta_mut().set_meta(id, meta);
    }
}

pub(crate) fn updated(
    snapshot: &Snapshot,
    relisted: Vec<Relisted>,
) -> Result<Snapshot, MergeError> {
    let mut next = snapshot.clone();
    for update in relisted {
        apply(&mut next, update)?;
    }
    Ok(next)
}
