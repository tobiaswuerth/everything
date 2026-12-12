use core::char::ToLowercase;
use core::error::Error;
use core::fmt;

#[cfg(test)]
mod tests;

pub(crate) const NAMES_BUDGET: u32 = u32::MAX;
pub(crate) const SEPARATOR: char = '\\';
const NO_PARENT: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuildError {
    Full,
    UnknownParent,
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match *self {
            Self::Full => {
                "the index is full (at most 4 GiB of file names fit); exclude more paths in Settings"
            }
            Self::UnknownParent => "internal error: an entry was added before its parent folder",
        })
    }
}

impl Error for BuildError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct EntryId(u32);

impl EntryId {
    pub(crate) const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn raw(self) -> u32 {
        self.0
    }

    pub(crate) fn slot(self) -> usize {
        widen(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// An entry's kind, size, and times in seconds since 1970; a creation time of 0 is unknown.
pub(crate) struct Meta {
    created: i64,
    is_dir: bool,
    modified: i64,
    size: u64,
}

impl Meta {
    pub(crate) const fn created(self) -> i64 {
        self.created
    }

    pub(crate) const fn dir(modified: i64) -> Self {
        Self { created: 0, is_dir: true, modified, size: 0 }
    }

    pub(crate) const fn file(size: u64, modified: i64) -> Self {
        Self { created: 0, is_dir: false, modified, size }
    }

    pub(crate) const fn is_dir(self) -> bool {
        self.is_dir
    }

    pub(crate) const fn modified(self) -> i64 {
        self.modified
    }

    pub(crate) const fn size(self) -> u64 {
        self.size
    }

    pub(crate) const fn with_created(self, created: i64) -> Self {
        Self { created, ..self }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Names {
    folded: String,
    folded_starts: Vec<u32>,
    text: String,
    text_starts: Vec<u32>,
}

impl Names {
    pub(crate) const fn budget_used(&self) -> usize {
        if self.folded.len() > self.text.len() { self.folded.len() } else { self.text.len() }
    }

    pub(crate) fn folded(&self, id: EntryId) -> &str {
        let start = self.folded_start(id.slot());
        let end = self.folded_start(id.slot().saturating_add(1)).saturating_sub(1);
        self.folded.get(start..end).unwrap_or_default()
    }

    pub(crate) fn folded_start(&self, slot: usize) -> usize {
        self.folded_starts.get(slot).map_or(self.folded.len(), |&start| widen(start))
    }

    pub(crate) fn folded_text(&self) -> &str {
        &self.folded
    }

    pub(crate) fn id_at(&self, offset: usize, from: usize) -> EntryId {
        let starts = &self.folded_starts;
        let mut span = 1_usize;
        while starts.get(from.saturating_add(span)).is_some_and(|&start| widen(start) <= offset) {
            span = span.saturating_mul(2);
        }
        let end = from.saturating_add(span).saturating_add(1).min(starts.len());
        let window = starts.get(from..end).unwrap_or_default();
        let position = from.saturating_add(window.partition_point(|&start| widen(start) <= offset));
        EntryId(u32::try_from(position.saturating_sub(1)).unwrap_or(NO_PARENT))
    }

    pub(crate) const fn len(&self) -> usize {
        self.text_starts.len().saturating_sub(1)
    }

    pub(crate) fn name(&self, id: EntryId) -> &str {
        let start = self.text_starts.get(id.slot()).copied().map_or(0, widen);
        let end = self.text_starts.get(id.slot().saturating_add(1)).copied().map_or(0, widen);
        self.text.get(start..end).unwrap_or_default()
    }

    fn new() -> Self {
        Self {
            folded: String::new(),
            folded_starts: vec![0],
            text: String::new(),
            text_starts: vec![0],
        }
    }

    fn push(&mut self, name: &str, folded: Option<&str>, limit: u32) -> Result<(), BuildError> {
        let before = self.folded.len();
        match folded {
            Some(known) => self.folded.push_str(known),
            None => self.folded.extend(folded_chars(name)),
        }
        self.folded.push('\0');
        let added = self.folded.len().saturating_sub(before);
        let ends = end_offset(before, added, limit).and_then(|folded_end| {
            Ok((folded_end, end_offset(self.text.len(), name.len(), limit)?))
        });
        let Ok((folded_end, text_end)) = ends else {
            self.folded.truncate(before);
            return Err(BuildError::Full);
        };
        self.folded_starts.push(folded_end);
        self.text.push_str(name);
        self.text_starts.push(text_end);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Index {
    created: Vec<i64>,
    dirs: Vec<bool>,
    modified: Vec<i64>,
    names: Names,
    parents: Vec<u32>,
    sizes: Vec<u64>,
}

impl Index {
    pub(crate) fn empty() -> Self {
        IndexBuilder::new(NAMES_BUDGET).finish()
    }

    pub(crate) fn folder(&self, id: EntryId) -> String {
        self.parent(id).map_or_else(String::new, |parent| self.path(parent))
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = EntryId> + use<> {
        (0..u32::try_from(self.len()).unwrap_or(NO_PARENT)).map(EntryId)
    }

    pub(crate) const fn len(&self) -> usize {
        self.names.len()
    }

    pub(crate) fn meta(&self, id: EntryId) -> Meta {
        let slot = id.slot();
        Meta {
            created: self.created.get(slot).copied().unwrap_or_default(),
            is_dir: self.dirs.get(slot).copied().unwrap_or_default(),
            modified: self.modified.get(slot).copied().unwrap_or_default(),
            size: self.sizes.get(slot).copied().unwrap_or_default(),
        }
    }

    pub(crate) fn name(&self, id: EntryId) -> &str {
        self.names.name(id)
    }

    pub(crate) const fn names(&self) -> &Names {
        &self.names
    }

    pub(crate) fn parent(&self, id: EntryId) -> Option<EntryId> {
        self.parents.get(id.slot()).copied().filter(|&raw| raw != NO_PARENT).map(EntryId)
    }

    pub(crate) fn parent_raw(&self, id: EntryId) -> u32 {
        self.parents.get(id.slot()).copied().unwrap_or(NO_PARENT)
    }

    pub(crate) fn path(&self, id: EntryId) -> String {
        let parent = |entry| self.parent(entry);
        PathBuffer::default().joined(id, parent, |entry| self.names.name(entry)).to_owned()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct IndexBuilder {
    index: Index,
    limit: u32,
}

impl IndexBuilder {
    pub(crate) fn finish(self) -> Index {
        let mut index = self.index;
        index.created.shrink_to_fit();
        index.dirs.shrink_to_fit();
        index.modified.shrink_to_fit();
        index.parents.shrink_to_fit();
        index.sizes.shrink_to_fit();
        index.names.folded.shrink_to_fit();
        index.names.folded_starts.shrink_to_fit();
        index.names.text.shrink_to_fit();
        index.names.text_starts.shrink_to_fit();
        index
    }

    pub(crate) const fn index(&self) -> &Index {
        &self.index
    }

    pub(crate) fn new(limit: u32) -> Self {
        Self {
            index: Index {
                created: Vec::new(),
                dirs: Vec::new(),
                modified: Vec::new(),
                names: Names::new(),
                parents: Vec::new(),
                sizes: Vec::new(),
            },
            limit,
        }
    }

    pub(crate) fn push(
        &mut self,
        parent: Option<EntryId>,
        name: &str,
        meta: Meta,
    ) -> Result<EntryId, BuildError> {
        self.push_named(parent, (name, None), meta)
    }

    pub(crate) fn push_copy(
        &mut self,
        parent: Option<EntryId>,
        source: (&Index, EntryId),
        meta: Meta,
    ) -> Result<EntryId, BuildError> {
        let (index, id) = source;
        let names = index.names();
        self.push_named(parent, (names.name(id), Some(names.folded(id))), meta)
    }

    fn push_named(
        &mut self,
        parent: Option<EntryId>,
        name: (&str, Option<&str>),
        meta: Meta,
    ) -> Result<EntryId, BuildError> {
        let id = u32::try_from(self.index.len()).map_err(|_overflow| BuildError::Full)?;
        let parent_raw = match parent {
            None => NO_PARENT,
            Some(EntryId(raw)) if raw < id => raw,
            Some(_) => return Err(BuildError::UnknownParent),
        };
        self.index.names.push(name.0, name.1, self.limit)?;
        self.index.parents.push(parent_raw);
        self.index.sizes.push(meta.size);
        self.index.modified.push(meta.modified);
        self.index.created.push(meta.created);
        self.index.dirs.push(meta.is_dir);
        Ok(EntryId(id))
    }

    pub(crate) fn reserve_like(&mut self, sources: &[&Index]) {
        let total = |size: fn(&Index) -> usize| -> usize {
            sources.iter().map(|&source| size(source)).fold(0, usize::saturating_add)
        };
        let entries = total(Index::len);
        let index = &mut self.index;
        index.created.reserve_exact(entries);
        index.dirs.reserve_exact(entries);
        index.modified.reserve_exact(entries);
        index.parents.reserve_exact(entries);
        index.sizes.reserve_exact(entries);
        index.names.folded.reserve_exact(total(|source| source.names.folded.len()));
        index.names.folded_starts.reserve_exact(entries);
        index.names.text.reserve_exact(total(|source| source.names.text.len()));
        index.names.text_starts.reserve_exact(entries);
    }
}

#[derive(Debug, Default)]
pub(crate) struct PathBuffer {
    chain: Vec<EntryId>,
    text: String,
}

impl PathBuffer {
    pub(crate) fn joined<'entries, P, N>(&mut self, id: EntryId, parent: P, part: N) -> &str
    where
        P: Fn(EntryId) -> Option<EntryId>,
        N: Fn(EntryId) -> &'entries str,
    {
        self.chain.clear();
        self.text.clear();
        let mut current = Some(id);
        while let Some(entry) = current {
            self.chain.push(entry);
            current = parent(entry);
        }
        for (position, &entry) in self.chain.iter().rev().enumerate() {
            if position > 0 {
                self.text.push(SEPARATOR);
            }
            self.text.push_str(part(entry));
        }
        &self.text
    }
}

fn end_offset(current: usize, added: usize, limit: u32) -> Result<u32, BuildError> {
    current
        .checked_add(added)
        .and_then(|end| u32::try_from(end).ok())
        .filter(|&end| end <= limit)
        .ok_or(BuildError::Full)
}

pub(crate) fn fold(text: &str) -> String {
    folded_chars(text).collect()
}

fn folded_chars(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars()
        .flat_map(folded_char)
        .map(|character| if character == '\0' { char::REPLACEMENT_CHARACTER } else { character })
}

// Each letter folds through its upper case, so letters that share one match in a search and sort
// together, like final and medial sigma, long s and s, or K and the Kelvin sign, though Windows
// keeps such names apart and takes for one only names that differ in case. A letter whose upper
// case takes several letters, like sharp s, stays itself.
fn folded_char(character: char) -> ToLowercase {
    if character.is_ascii() {
        return character.to_lowercase();
    }
    let mut upper = character.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(single), None) => single.to_lowercase(),
        _ => character.to_lowercase(),
    }
}

pub(crate) fn widen(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
