use core::mem;

use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::index::{EntryId, Index, widen};

#[cfg(test)]
mod tests;

#[derive(Debug, Default)]
pub(crate) struct Tree {
    children: Vec<EntryId>,
    offsets: Vec<u32>,
    roots: Vec<EntryId>,
}

impl Tree {
    pub(crate) fn children(&self, folder: EntryId) -> &[EntryId] {
        let offset = |slot: usize| self.offsets.get(slot).copied().map_or(0, widen);
        let (first, last) = (offset(folder.slot()), offset(folder.slot().saturating_add(1)));
        self.children.get(first..last).unwrap_or_default()
    }

    pub(crate) fn levels(&self, index: &Index) -> Vec<Vec<EntryId>> {
        let folder = |id: &EntryId| index.meta(*id).is_dir();
        let mut levels = Vec::new();
        let mut current: Vec<EntryId> = self.roots.iter().copied().filter(folder).collect();
        while !current.is_empty() {
            let next = current
                .par_iter()
                .flat_map_iter(|&above| self.children(above).iter().copied().filter(folder))
                .collect();
            levels.push(mem::replace(&mut current, next));
        }
        levels
    }

    pub(crate) fn new(index: &Index) -> Self {
        Self::ordered(index, index.ids())
    }

    pub(crate) fn ordered<I>(index: &Index, order: I) -> Self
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
        Self { children, offsets, roots }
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
