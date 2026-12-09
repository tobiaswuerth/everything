use core::cmp::Reverse;

use memchr::memmem::Finder;
use rayon::iter::{
    IndexedParallelIterator as _, IntoParallelIterator as _, IntoParallelRefIterator as _,
    ParallelIterator as _,
};

use super::index::{EntryId, Index, Names, PathBuffer, SEPARATOR, fold};
use super::order::{Catalog, Column, Direction};

#[cfg(test)]
mod tests;

const CHUNKS_PER_THREAD: usize = 8;

#[derive(Clone, Debug)]
pub(crate) struct Query {
    name_terms: Vec<Finder<'static>>,
    path_terms: Vec<Finder<'static>>,
}

impl Query {
    fn accepts_path(&self, index: &Index, buffer: &mut PathBuffer, id: EntryId) -> bool {
        let path = buffer.folded(index, id).as_bytes();
        self.path_terms.iter().all(|term| term.find(path).is_some())
    }

    pub(crate) fn matching(&self, index: &Index) -> Vec<EntryId> {
        let candidates = match self.name_terms.split_first() {
            None => index.ids().collect(),
            Some((first, rest)) => {
                let names = index.names();
                let hits = scan_names(names, first);
                hits.into_par_iter()
                    .filter(|&id| {
                        rest.iter().all(|term| term.find(names.folded(id).as_bytes()).is_some())
                    })
                    .collect()
            }
        };
        if self.path_terms.is_empty() {
            return candidates;
        }
        candidates
            .into_par_iter()
            .map_init(PathBuffer::default, |buffer, id| {
                self.accepts_path(index, buffer, id).then_some(id)
            })
            .flatten()
            .collect()
    }

    pub(crate) fn parse(text: &str) -> Self {
        let mut name_terms = Vec::new();
        let mut path_terms = Vec::new();
        for term in text.split_whitespace() {
            let folded = fold(term).replace('/', "\\");
            let finder = Finder::new(folded.as_bytes()).into_owned();
            if folded.contains(SEPARATOR) {
                path_terms.push(finder);
            } else {
                name_terms.push(finder);
            }
        }
        name_terms.sort_by_key(|term| Reverse(term.needle().len()));
        Self { name_terms, path_terms }
    }
}

fn hits_in(names: &Names, term: &Finder<'_>, first: usize, last: usize) -> Vec<EntryId> {
    let text = names.folded_text().as_bytes();
    let end = names.folded_start(last);
    let mut position = names.folded_start(first);
    let mut hits = Vec::new();
    while let Some(offset) = text.get(position..end).and_then(|window| term.find(window)) {
        let id = names.id_at(position.saturating_add(offset));
        hits.push(id);
        position = names.folded_start(id.slot().saturating_add(1));
    }
    hits
}

fn scan_names(names: &Names, term: &Finder<'_>) -> Vec<EntryId> {
    let count = names.len();
    let chunks = rayon::current_num_threads().saturating_mul(CHUNKS_PER_THREAD);
    let size = count.div_ceil(chunks).max(1);
    let bounds: Vec<(usize, usize)> = (0..count)
        .step_by(size)
        .map(|first| (first, first.saturating_add(size).min(count)))
        .collect();
    bounds.par_iter().flat_map_iter(|&(first, last)| hits_in(names, term, first, last)).collect()
}

pub(crate) fn sorted(
    catalog: &Catalog,
    matches: &[EntryId],
    column: Column,
    direction: Direction,
) -> Vec<EntryId> {
    let order = catalog.order(column);
    let mut pending = matches.iter().peekable();
    let selected: Vec<bool> =
        (0..order.len()).map(|slot| pending.next_if(|id| id.slot() == slot).is_some()).collect();
    let keep = |id: &EntryId| selected.get(id.slot()).copied().unwrap_or_default();
    match direction {
        Direction::Ascending => order.par_iter().filter(|id| keep(id)).copied().collect(),
        Direction::Descending => order.par_iter().rev().filter(|id| keep(id)).copied().collect(),
    }
}
