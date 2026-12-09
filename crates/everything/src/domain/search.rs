use core::cmp::Reverse;

use memchr::memmem::Finder;
use rayon::iter::{IntoParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _};

use super::index::{EntryId, Names, PathBuffer, SEPARATOR, fold};
use super::rows::Matches;
use super::snapshot::Snapshot;

#[cfg(test)]
mod tests;

const CHUNKS_PER_THREAD: usize = 8;

#[derive(Clone, Debug)]
pub(crate) struct Query {
    name_terms: Vec<Finder<'static>>,
    path_terms: Vec<Finder<'static>>,
}

impl Query {
    fn accepts_path(&self, snapshot: &Snapshot, buffer: &mut PathBuffer, id: EntryId) -> bool {
        let parent = |entry| snapshot.parent(entry);
        let path = buffer.joined(id, parent, |entry| snapshot.folded(entry)).as_bytes();
        self.path_terms.iter().all(|term| term.find(path).is_some())
    }

    fn candidates(&self, names: &Names) -> Vec<EntryId> {
        let Some((first, rest)) = self.name_terms.split_first() else {
            return (0..u32::try_from(names.len()).unwrap_or(u32::MAX))
                .map(EntryId::from_raw)
                .collect();
        };
        scan_names(names, first)
            .into_par_iter()
            .filter(|&id| rest.iter().all(|term| term.find(names.folded(id).as_bytes()).is_some()))
            .collect()
    }

    pub(crate) fn matching(&self, snapshot: &Snapshot) -> Matches {
        let delta = snapshot.delta();
        let added = delta.added();
        let fresh =
            self.candidates(added.index().names()).into_iter().map(|local| added.unified(local));
        let mut extra = self.on_paths(snapshot, fresh.collect());
        if self.name_terms.is_empty() && self.path_terms.is_empty() {
            let moved = delta
                .moved()
                .ones()
                .filter_map(|slot| u32::try_from(slot).ok())
                .map(EntryId::from_raw);
            extra.extend(moved.filter(|&id| snapshot.alive(id)));
            return Matches::new(None, extra);
        }
        let main = self.on_paths(snapshot, self.candidates(snapshot.main().index().names()));
        let (moved, kept): (Vec<EntryId>, Vec<EntryId>) =
            main.into_iter().partition(|id| delta.moved().contains(id.slot()));
        extra.extend(moved);
        Matches::new(Some(kept), extra)
    }

    fn on_paths(&self, snapshot: &Snapshot, candidates: Vec<EntryId>) -> Vec<EntryId> {
        if self.path_terms.is_empty() {
            return candidates.into_par_iter().filter(|&id| snapshot.alive(id)).collect();
        }
        candidates
            .into_par_iter()
            .map_init(PathBuffer::default, |buffer, id| {
                (snapshot.alive(id) && self.accepts_path(snapshot, buffer, id)).then_some(id)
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
