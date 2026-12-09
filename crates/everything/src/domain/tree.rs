use std::collections::HashMap;

use rayon::slice::ParallelSliceMut as _;

use super::index::{EntryId, Index};

#[cfg(test)]
mod tests;

const SEPARATORS: [char; 2] = ['\\', '/'];

#[derive(Debug)]
pub(crate) struct Tree<'index> {
    children: Vec<EntryId>,
    index: &'index Index,
    roots: Vec<EntryId>,
}

impl<'index> Tree<'index> {
    pub(crate) fn children(&self, folder: EntryId) -> &[EntryId] {
        let parent_of = |child: &EntryId| self.index.parent_raw(*child);
        let first = self.children.partition_point(|child| parent_of(child) < folder.raw());
        let last = self.children.partition_point(|child| parent_of(child) <= folder.raw());
        self.children.get(first..last).unwrap_or_default()
    }

    fn folder_named(&self, folder: EntryId, name: &str) -> Option<EntryId> {
        let named = |child: &&EntryId| self.index.name(**child) == name;
        self.children(folder)
            .iter()
            .filter(named)
            .copied()
            .find(|&child| self.index.meta(child).is_dir())
    }

    pub(crate) fn locate(&self, path: &str) -> Option<EntryId> {
        let (root, rest) = self.root_of(path)?;
        let mut folder = root;
        for part in rest.split(SEPARATORS).filter(|part| !part.is_empty()) {
            let Some(child) = self.folder_named(folder, part) else { break };
            folder = child;
        }
        Some(folder)
    }

    pub(crate) fn named(&self, folder: EntryId) -> HashMap<&'index str, EntryId> {
        self.children(folder).iter().map(|&child| (self.index.name(child), child)).collect()
    }

    pub(crate) fn new(index: &'index Index) -> Self {
        Self::sorted_by(index, EntryId::raw)
    }

    fn root_of<'path>(&self, path: &'path str) -> Option<(EntryId, &'path str)> {
        self.roots
            .iter()
            .filter_map(|&root| {
                let name = self.index.name(root);
                let rest = path.strip_prefix(name)?;
                let whole =
                    rest.is_empty() || rest.starts_with(SEPARATORS) || name.ends_with(SEPARATORS);
                whole.then_some((root, rest))
            })
            .min_by_key(|(_, rest)| rest.len())
    }

    pub(crate) fn roots(&self) -> &[EntryId] {
        &self.roots
    }

    pub(crate) fn sorted_by<K, F>(index: &'index Index, key: F) -> Self
    where
        K: Ord + Send,
        F: Fn(EntryId) -> K + Sync,
    {
        let (mut roots, mut children): (Vec<EntryId>, Vec<EntryId>) =
            index.ids().partition(|&id| index.parent(id).is_none());
        roots.sort_unstable_by_key(|&id| key(id));
        children.par_sort_unstable_by_key(|&id| (index.parent_raw(id), key(id)));
        Self { children, index, roots }
    }
}
