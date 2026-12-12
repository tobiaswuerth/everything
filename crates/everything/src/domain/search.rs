use core::cmp::Reverse;

use memchr::memmem::Finder;
use rayon::iter::{IntoParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _};

use super::index::{EntryId, Names, SEPARATOR, fold};
use super::paths::PathTerm;
use super::rows::Matches;
use super::snapshot::Snapshot;

#[cfg(test)]
mod tests;

const CHUNKS_PER_THREAD: usize = 8;

#[derive(Clone, Debug)]
pub(crate) struct Query {
    name_terms: Vec<Finder<'static>>,
    path_terms: Vec<PathTerm>,
}

impl Query {
    fn accepted(&self, snapshot: &Snapshot, states: &[Vec<u32>], id: EntryId) -> bool {
        if !snapshot.alive(id) {
            return false;
        }
        if self.path_terms.is_empty() {
            return true;
        }
        let (parent, name) = (snapshot.parent(id), snapshot.folded(id).as_bytes());
        self.path_terms
            .iter()
            .zip(states)
            .all(|(term, folders)| term.accepts(folders, parent, name))
    }

    fn candidates(&self, names: &Names) -> Option<Vec<EntryId>> {
        let (first, rest) = self.name_terms.split_first()?;
        let hits = scan_names(names, first).into_par_iter();
        Some(
            hits.filter(|&id| {
                rest.iter().all(|term| term.find(names.folded(id).as_bytes()).is_some())
            })
            .collect(),
        )
    }

    fn found(
        &self,
        snapshot: &Snapshot,
        states: &[Vec<u32>],
        names: &Names,
        first: u32,
    ) -> Vec<EntryId> {
        let unified = |local: EntryId| EntryId::from_raw(first.saturating_add(local.raw()));
        let keep = |&id: &EntryId| self.accepted(snapshot, states, id);
        self.candidates(names).map_or_else(
            || {
                let all = 0..u32::try_from(names.len()).unwrap_or(u32::MAX);
                all.into_par_iter()
                    .map(|local| unified(EntryId::from_raw(local)))
                    .filter(keep)
                    .collect()
            },
            |list| list.into_par_iter().map(unified).filter(keep).collect(),
        )
    }

    pub(crate) fn matching(&self, snapshot: &Snapshot) -> Matches {
        let delta = snapshot.delta();
        let added = delta.added();
        let states = self.path_states(snapshot);
        let mut extra = self.found(snapshot, &states, added.index().names(), added.first());
        if self.name_terms.is_empty() && self.path_terms.is_empty() {
            let changed = delta
                .changed()
                .ones()
                .filter_map(|slot| u32::try_from(slot).ok())
                .map(EntryId::from_raw);
            extra.extend(changed.filter(|&id| snapshot.alive(id)));
            return Matches::new(None, extra);
        }
        let main = self.found(snapshot, &states, snapshot.main().index().names(), 0);
        if delta.changed().is_empty() {
            return Matches::new(Some(main), extra);
        }
        let (changed, kept): (Vec<EntryId>, Vec<EntryId>) =
            main.into_par_iter().partition(|id| delta.changed().contains(id.slot()));
        extra.extend(changed);
        Matches::new(Some(kept), extra)
    }

    pub(crate) fn parse(text: &str) -> Self {
        let mut name_terms = Vec::new();
        let mut path_terms = Vec::new();
        for term in terms(text) {
            let folded = fold(&term).replace('/', "\\");
            if folded.contains(SEPARATOR) {
                path_terms.push(PathTerm::new(folded.as_bytes()));
            } else {
                name_terms.push(Finder::new(folded.as_bytes()).into_owned());
            }
        }
        name_terms.sort_by_key(|term| Reverse(term.needle().len()));
        Self { name_terms, path_terms }
    }

    fn path_states(&self, snapshot: &Snapshot) -> Vec<Vec<u32>> {
        if self.path_terms.is_empty() {
            return Vec::new();
        }
        let main = snapshot.main();
        let slots = main.index().len().saturating_add(snapshot.delta().added().index().len());
        let fresh = added_levels(snapshot);
        let levels = || main.levels().iter().chain(&fresh).map(Vec::as_slice);
        let parent = |id| snapshot.parent(id);
        let name = |id| snapshot.folded(id).as_bytes();
        self.path_terms
            .iter()
            .map(|term| term.folder_states(levels(), slots, parent, name))
            .collect()
    }
}

fn added_levels(snapshot: &Snapshot) -> Vec<Vec<EntryId>> {
    let added = snapshot.delta().added();
    let mut depths: Vec<usize> = Vec::with_capacity(added.index().len());
    let mut levels: Vec<Vec<EntryId>> = Vec::new();
    for local in added.index().ids() {
        let id = added.unified(local);
        let above = added.parent(id).and_then(|parent| added.local(parent));
        let depth = above
            .and_then(|folder| depths.get(folder.slot()))
            .map_or(0, |&depth| depth.saturating_add(1));
        depths.push(depth);
        if added.index().meta(local).is_dir() && snapshot.alive(id) {
            if levels.len() <= depth {
                levels.resize_with(depth.saturating_add(1), Vec::new);
            }
            levels.get_mut(depth).into_iter().for_each(|level| level.push(id));
        }
    }
    levels
}

fn hits_in(names: &Names, term: &Finder<'_>, first: usize, last: usize) -> Vec<EntryId> {
    let text = names.folded_text().as_bytes();
    let end = names.folded_start(last);
    let mut position = names.folded_start(first);
    let mut cursor = first;
    let mut hits = Vec::new();
    while let Some(offset) = text.get(position..end).and_then(|window| term.find(window)) {
        let id = names.id_at(position.saturating_add(offset), cursor);
        hits.push(id);
        cursor = id.slot().saturating_add(1);
        position = names.folded_start(cursor);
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

// A path as one term of a search, or one argument of a command: in double quotes when it holds a
// space of any kind, which would split it into terms.
pub(crate) fn quoted(path: String) -> String {
    if path.contains(char::is_whitespace) { format!("\"{path}\"") } else { path }
}

// The terms of a search: the words between spaces, and anything between double quotes as one,
// spaces and all; a quote left open runs to the end.
fn terms(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (position, part) in text.split('"').enumerate() {
        if position.is_multiple_of(2) {
            found.extend(part.split_whitespace().map(str::to_owned));
        } else {
            found.extend(Some(part).filter(|quoted| !quoted.is_empty()).map(str::to_owned));
        }
    }
    found
}

// The search that lists what lies in the folder an entry is, or for a file the folder it lies
// in: the folder's path and a separator, one term.
pub(crate) fn within(snapshot: &Snapshot, id: EntryId) -> String {
    let folder = if snapshot.meta(id).is_dir() { Some(id) } else { snapshot.parent(id) };
    inside(&folder.map_or_else(String::new, |held| snapshot.path(held)))
}

// The search that lists what lies in the folder of the path given: the path and a separator.
pub(crate) fn inside(folder: &str) -> String {
    quoted(format!("{folder}{SEPARATOR}"))
}
