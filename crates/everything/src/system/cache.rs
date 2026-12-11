use core::error::Error;
use core::{fmt, iter, str};
use std::fs::File;
use std::io::{self, BufReader, Read as _, Write};
use std::path::{Path, PathBuf};

use super::scan::ScanReport;
use super::{atomic, data_dir};
use crate::domain::index::{BuildError, EntryId, Index, IndexBuilder, Meta, widen};

#[cfg(test)]
mod tests;

const DIR_KIND: u8 = 1;
const ENDS_EARLY: &str = "it ends early";
const ENTRY_BYTES: u64 = 25;
const FILE: &str = "index.bin";
const FILE_KIND: u8 = 0;
const MAGIC: &[u8; 16] = b"everything index";
const NO_PARENT: u32 = u32::MAX;
const TEXT_BYTES: u64 = 4;
// Version 2 keeps each entry's creation time; version 1, which 0.5.0 and earlier wrote, loads with
// none known, until the next scan finds them.
const DATELESS: u32 = 1;
const VERSION: u32 = 2;

#[derive(Debug)]
enum Problem {
    Damaged(&'static str),
    Io(io::Error),
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug)]
pub(crate) struct CacheError {
    path: PathBuf,
    problem: Problem,
}

impl fmt::Display for CacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match &self.problem {
            Problem::Damaged(detail) => write!(formatter, "{path} is damaged ({detail})"),
            Problem::Io(error) => write!(formatter, "could not access {path}: {error}"),
        }
    }
}

impl Error for CacheError {}

#[derive(Clone, Debug)]
pub(crate) struct IndexCache {
    dir: PathBuf,
    path: PathBuf,
}

impl IndexCache {
    fn error(&self, problem: Problem) -> CacheError {
        CacheError { path: self.path.clone(), problem }
    }

    pub(crate) fn in_dir(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf(), path: dir.join(FILE) }
    }

    pub(crate) fn load(&self, key: &str, limit: u32) -> Result<Option<ScanReport>, CacheError> {
        self.read(key, limit).map_err(|problem| self.error(problem))
    }

    fn read(&self, key: &str, limit: u32) -> Result<Option<ScanReport>, Problem> {
        let Some(mut reader) = opened(&self.path)? else { return Ok(None) };
        if !reader.made_for(key)? {
            return Ok(None);
        }
        let unreadable = reader.unreadable()?;
        let index = reader.entries(limit)?;
        if reader.remaining > 0 {
            return Err(Problem::Damaged("it has bytes after its last entry"));
        }
        Ok(Some(ScanReport::new(index, unreadable)))
    }

    pub(crate) fn save(
        &self,
        key: &str,
        index: &Index,
        unreadable: &[String],
    ) -> Result<(), CacheError> {
        data_dir::ensure(&self.dir)
            .and_then(|()| {
                atomic::replace(&self.dir, FILE, |output| {
                    write_index(output, key, index, unreadable)
                })
            })
            .map_err(|error| self.error(Problem::Io(error)))
    }
}

#[derive(Debug)]
struct Reader {
    buffer: Vec<u8>,
    input: BufReader<File>,
    remaining: u64,
    version: u32,
}

impl Reader {
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Problem> {
        let mut bytes = [0; N];
        self.take(u64::try_from(N).unwrap_or(u64::MAX))?;
        self.input.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn count(&mut self, smallest: u64) -> Result<u32, Problem> {
        let count = self.u32()?;
        if u64::from(count).saturating_mul(smallest) > self.remaining {
            return Err(Problem::Damaged(ENDS_EARLY));
        }
        Ok(count)
    }

    fn entries(&mut self, limit: u32) -> Result<Index, Problem> {
        let mut builder = IndexBuilder::new(limit);
        for _ in 0..self.count(ENTRY_BYTES)? {
            let (parent, meta) = self.entry()?;
            let name = self.text()?;
            if !is_possible_name(name, parent.is_none()) {
                return Err(Problem::Damaged("an entry has an invalid name"));
            }
            let _id = builder.push(parent, name, meta).map_err(unbuildable)?;
            if parent.is_some_and(|folder| !builder.index().meta(folder).is_dir()) {
                return Err(Problem::Damaged("an entry is inside a file"));
            }
        }
        Ok(builder.finish())
    }

    fn entry(&mut self) -> Result<(Option<EntryId>, Meta), Problem> {
        let raw_parent = self.u32()?;
        let size = u64::from_le_bytes(self.array()?);
        let modified = i64::from_le_bytes(self.array()?);
        let created = if self.version == DATELESS { 0 } else { i64::from_le_bytes(self.array()?) };
        let kind = match self.array::<1>()? {
            [FILE_KIND] => Meta::file(size, modified),
            [DIR_KIND] => Meta::dir(modified),
            [_] => return Err(Problem::Damaged("an entry has an unknown kind")),
        };
        let parent = (raw_parent != NO_PARENT).then_some(EntryId::from_raw(raw_parent));
        Ok((parent, kind.with_created(created)))
    }

    fn made_for(&mut self, key: &str) -> Result<bool, Problem> {
        if self.array::<16>()? != *MAGIC {
            return Err(Problem::Damaged("it is not an index file"));
        }
        self.version = self.u32()?;
        Ok([DATELESS, VERSION].contains(&self.version) && self.text()? == key)
    }

    fn take(&mut self, count: u64) -> Result<(), Problem> {
        self.remaining = self.remaining.checked_sub(count).ok_or(Problem::Damaged(ENDS_EARLY))?;
        Ok(())
    }

    fn text(&mut self) -> Result<&str, Problem> {
        let length = self.u32()?;
        self.take(u64::from(length))?;
        self.buffer.resize(widen(length), 0);
        self.input.read_exact(&mut self.buffer)?;
        str::from_utf8(&self.buffer)
            .map_err(|_invalid| Problem::Damaged("a name is not valid UTF-8"))
    }

    fn u32(&mut self) -> Result<u32, Problem> {
        self.array().map(u32::from_le_bytes)
    }

    fn unreadable(&mut self) -> Result<Vec<String>, Problem> {
        let count = self.count(TEXT_BYTES)?;
        iter::repeat_with(|| self.text().map(str::to_owned)).take(widen(count)).collect()
    }
}

// Roots are full paths such as C:\Data; every other entry is a single name.
fn is_possible_name(name: &str, is_root: bool) -> bool {
    let forbidden = |byte: u8| byte == 0 || (!is_root && matches!(byte, b'\\' | b'/'));
    !name.is_empty() && !name.bytes().any(forbidden)
}

fn opened(path: &Path) -> Result<Option<Reader>, Problem> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let remaining = file.metadata()?.len();
    Ok(Some(Reader { buffer: Vec::new(), input: BufReader::new(file), remaining, version: 0 }))
}

const fn unbuildable(error: BuildError) -> Problem {
    Problem::Damaged(match error {
        BuildError::Full => "its names do not fit",
        BuildError::UnknownParent => "an entry comes before its folder",
    })
}

fn write_index(
    output: &mut dyn Write,
    key: &str,
    index: &Index,
    unreadable: &[String],
) -> io::Result<()> {
    output.write_all(MAGIC)?;
    output.write_all(&VERSION.to_le_bytes())?;
    write_text(output, key)?;
    write_count(output, unreadable.len())?;
    for path in unreadable {
        write_text(output, path)?;
    }
    write_count(output, index.len())?;
    index.ids().try_for_each(|id| write_entry(output, index, id))
}

fn write_entry(output: &mut dyn Write, index: &Index, id: EntryId) -> io::Result<()> {
    let meta = index.meta(id);
    output.write_all(&index.parent_raw(id).to_le_bytes())?;
    output.write_all(&meta.size().to_le_bytes())?;
    output.write_all(&meta.modified().to_le_bytes())?;
    output.write_all(&meta.created().to_le_bytes())?;
    output.write_all(&[if meta.is_dir() { DIR_KIND } else { FILE_KIND }])?;
    write_text(output, index.name(id))
}

fn write_count(output: &mut dyn Write, count: usize) -> io::Result<()> {
    output.write_all(&u32::try_from(count).map_err(io::Error::other)?.to_le_bytes())
}

fn write_text(output: &mut dyn Write, text: &str) -> io::Result<()> {
    write_count(output, text.len())?;
    output.write_all(text.as_bytes())
}
