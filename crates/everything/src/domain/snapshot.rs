use alloc::sync::Arc;
use std::collections::HashMap;

use super::delta::Delta;
use super::index::{EntryId, Meta, PathBuffer};
use super::order::Catalog;

#[cfg(test)]
mod tests;

const SEPARATORS: [char; 2] = ['\\', '/'];

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    delta: Delta,
    main: Arc<Catalog>,
}

impl Snapshot {
    pub(crate) fn alive(&self, id: EntryId) -> bool {
        let known = self.delta.added().local(id).map_or_else(
            || id.slot() < self.main.index().len(),
            |local| local.slot() < self.delta.added().index().len(),
        );
        known && !self.delta.is_gone(id)
    }

    pub(crate) const fn delta(&self) -> &Delta {
        &self.delta
    }

    pub(crate) const fn delta_mut(&mut self) -> &mut Delta {
        &mut self.delta
    }

    pub(crate) fn folded(&self, id: EntryId) -> &str {
        self.delta.added().local(id).map_or_else(
            || self.main.index().names().folded(id),
            |local| self.delta.added().index().names().folded(local),
        )
    }

    pub(crate) const fn main(&self) -> &Arc<Catalog> {
        &self.main
    }

    pub(crate) fn meta(&self, id: EntryId) -> Meta {
        self.delta.meta(id).unwrap_or_else(|| {
            self.delta.added().local(id).map_or_else(
                || self.main.index().meta(id),
                |local| self.delta.added().index().meta(local),
            )
        })
    }

    pub(crate) fn name(&self, id: EntryId) -> &str {
        self.delta.added().local(id).map_or_else(
            || self.main.index().name(id),
            |local| self.delta.added().index().name(local),
        )
    }

    pub(crate) fn new(main: Arc<Catalog>, limit: u32) -> Self {
        let index = main.index();
        let first = u32::try_from(index.len()).unwrap_or(u32::MAX);
        let used = u32::try_from(index.names().budget_used()).unwrap_or(u32::MAX);
        Self { delta: Delta::new(first, limit.saturating_sub(used)), main }
    }

    pub(crate) fn parent(&self, id: EntryId) -> Option<EntryId> {
        match self.delta.added().local(id) {
            None => self.main.index().parent(id),
            Some(_) => self.delta.added().parent(id),
        }
    }

    pub(crate) fn path(&self, id: EntryId) -> String {
        if self.delta.added().local(id).is_none() {
            return self.main.index().path(id);
        }
        let parent = |entry| self.parent(entry);
        PathBuffer::default().joined(id, parent, |entry| self.name(entry)).to_owned()
    }
}

pub(crate) type Listing<'snapshot> = HashMap<&'snapshot str, EntryId>;

#[derive(Debug)]
pub(crate) struct Locator<'snapshot, L = fn(&'snapshot Snapshot, EntryId) -> Listing<'snapshot>> {
    folders: HashMap<EntryId, Listing<'snapshot>>,
    list: L,
    snapshot: &'snapshot Snapshot,
}

impl<'snapshot> Locator<'snapshot> {
    pub(crate) fn new(snapshot: &'snapshot Snapshot) -> Self {
        Self::listing(snapshot, folders_named)
    }
}

impl<'snapshot, L> Locator<'snapshot, L>
where
    L: FnMut(&'snapshot Snapshot, EntryId) -> Listing<'snapshot>,
{
    pub(crate) fn listing(snapshot: &'snapshot Snapshot, list: L) -> Self {
        Self { folders: HashMap::new(), list, snapshot }
    }

    pub(crate) fn locate(&mut self, path: &str) -> Option<EntryId> {
        let (root, rest) = root_of(self.snapshot, path)?;
        let mut current = root;
        for part in rest.split(SEPARATORS).filter(|part| !part.is_empty()) {
            let (snapshot, list) = (self.snapshot, &mut self.list);
            let named = self.folders.entry(current).or_insert_with(|| list(snapshot, current));
            let Some(&child) = named.get(part) else { break };
            current = child;
        }
        Some(current)
    }
}

pub(crate) fn children(snapshot: &Snapshot, folder: EntryId) -> Vec<EntryId> {
    let main = match snapshot.delta().added().local(folder) {
        None => snapshot.main().tree().children(folder),
        Some(_) => &[],
    };
    let added = snapshot.delta().added().children(folder);
    main.iter().chain(added).copied().filter(|&child| snapshot.alive(child)).collect()
}

pub(crate) fn folder(snapshot: &Snapshot, id: EntryId) -> String {
    match snapshot.delta().added().local(id) {
        None => snapshot.main().index().folder(id),
        Some(_) => snapshot.parent(id).map_or_else(String::new, |parent| snapshot.path(parent)),
    }
}

fn folders_named(snapshot: &Snapshot, folder: EntryId) -> Listing<'_> {
    let folders =
        children(snapshot, folder).into_iter().filter(|&child| snapshot.meta(child).is_dir());
    folders.map(|child| (snapshot.name(child), child)).collect()
}

pub(crate) fn named(snapshot: &Snapshot, folder: EntryId) -> HashMap<&str, EntryId> {
    children(snapshot, folder).into_iter().map(|child| (snapshot.name(child), child)).collect()
}

fn root_of<'path>(snapshot: &Snapshot, path: &'path str) -> Option<(EntryId, &'path str)> {
    snapshot
        .main()
        .tree()
        .roots()
        .iter()
        .filter(|&&root| snapshot.alive(root))
        .filter_map(|&root| {
            let name = snapshot.name(root);
            let rest = path.strip_prefix(name)?;
            let whole =
                rest.is_empty() || rest.starts_with(SEPARATORS) || name.ends_with(SEPARATORS);
            whole.then_some((root, rest))
        })
        .min_by_key(|(_, rest)| rest.len())
}

// The entries at the paths given that are still where their paths say.
pub(crate) fn located<'paths, I>(snapshot: &Snapshot, paths: I) -> Vec<EntryId>
where
    I: IntoIterator<Item = &'paths String>,
{
    let mut locator = Locator::new(snapshot);
    let found = paths
        .into_iter()
        .filter_map(|path| locator.locate(path).filter(|&id| snapshot.path(id) == *path));
    found.collect()
}
