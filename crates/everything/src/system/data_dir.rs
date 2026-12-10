use core::hash::BuildHasher as _;
use std::collections::hash_map::RandomState;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

const ATTEMPTS: usize = 16;
pub(crate) const FOLDER: &str = "everything-index";
const MARKER: &str = ".everything-index";
const SUFFIX_LENGTH: usize = 8;

fn claim(dir: &Path) -> io::Result<bool> {
    if !dir.exists() {
        fs::create_dir_all(dir)?;
    }
    let usable = is_empty_dir(dir);
    if usable {
        drop(OpenOptions::new().create(true).append(true).open(dir.join(MARKER))?);
    }
    Ok(usable)
}

// Made again with its marker when deleted while the app runs, so that the next start finds the
// files written into it.
pub(crate) fn ensure(dir: &Path) -> io::Result<()> {
    claim(dir).map(drop)
}

fn is_candidate(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|text| text.strip_prefix(FOLDER))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

fn listing(dir: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(dir)?.map(|entry| entry.map(|found| found.path())).collect()
}

fn owned(appdata: &Path) -> io::Result<Option<PathBuf>> {
    let mut found = listing(appdata)?;
    found.retain(|path| path.file_name().is_some_and(is_candidate) && path.join(MARKER).is_file());
    found.sort();
    Ok(found.into_iter().next())
}

pub(crate) fn random_suffix() -> String {
    let hash = RandomState::new().hash_one(FOLDER);
    format!("{hash:016x}").get(..SUFFIX_LENGTH).unwrap_or_default().to_owned()
}

pub(crate) fn resolve(appdata: &Path, suffix: &mut dyn FnMut() -> String) -> io::Result<PathBuf> {
    if let Some(dir) = owned(appdata)? {
        return Ok(dir);
    }
    let base = appdata.join(FOLDER);
    if claim(&base)? {
        return Ok(base);
    }
    for _attempt in 0..ATTEMPTS {
        let candidate = appdata.join(format!("{FOLDER}-{}", suffix()));
        if claim(&candidate)? {
            return Ok(candidate);
        }
    }
    let message = format!("no free folder name like {FOLDER}-<suffix> in {}", appdata.display());
    Err(io::Error::new(io::ErrorKind::AlreadyExists, message))
}
