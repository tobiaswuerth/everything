use std::collections::HashMap;

use super::index::{EntryId, Index, widen};

#[cfg(test)]
mod tests;

const SEPARATORS: [char; 2] = ['\\', '/'];

#[derive(Debug)]
pub(crate) struct Tree<'index> {
    children: Vec<EntryId>,
    index: &'index Index,
    offsets: Vec<u32>,
    roots: Vec<EntryId>,
}

impl<'index> Tree<'index> {
    pub(crate) fn children(&self, folder: EntryId) -> &[EntryId] {
        let offset = |slot: usize| self.offsets.get(slot).copied().map_or(0, widen);
        let (first, last) = (offset(folder.slot()), offset(folder.slot().saturating_add(1)));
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
        Self::ordered(index, index.ids())
    }

    pub(crate) fn ordered<I>(index: &'index Index, order: I) -> Self
    where
        I: IntoIterator<Item = EntryId>,
    {
        let offsets = child_offsets(index);
        let mut next = offsets.clone();
        let total = offsets.last().copied().map_or(0, widen);
        let mut children = vec![EntryId::from_raw(0); total];
        let mut roots = Vec::new();
        for id in order {
            let Some(parent) = index.parent(id) else {
                roots.push(id);
                continue;
            };
            next.get_mut(parent.slot()).into_iter().for_each(|cursor| {
                children.get_mut(widen(*cursor)).into_iter().for_each(|place| *place = id);
                *cursor = cursor.saturating_add(1);
            });
        }
        Self { children, index, offsets, roots }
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
}

fn child_offsets(index: &Index) -> Vec<u32> {
    let mut offsets = vec![0_u32; index.len().saturating_add(1)];
    for parent in index.ids().filter_map(|id| index.parent(id)) {
        offsets
            .get_mut(parent.slot().saturating_add(1))
            .into_iter()
            .for_each(|count| *count = count.saturating_add(1));
    }
    let mut total = 0_u32;
    for offset in &mut offsets {
        total = total.saturating_add(*offset);
        *offset = total;
    }
    offsets
}
