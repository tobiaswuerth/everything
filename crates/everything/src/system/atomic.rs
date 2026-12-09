use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::ffi::OsString;
use std::fs::{self, DirEntry, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::process;

#[cfg(test)]
mod tests;

// A write keeps its temporary file busy and renames it within seconds, so one untouched for this
// long was left behind by a process that ended mid-write, even when another instance shares the
// folder.
const LEFTOVER_AGE: Duration = Duration::from_hours(1);

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

pub(crate) fn replace<F>(path: &Path, write: F) -> io::Result<()>
where
    F: FnOnce(&mut BufWriter<File>) -> io::Result<()>,
{
    let temporary = temporary_beside(path);
    written(&temporary, write)
        .and_then(|()| fs::rename(&temporary, path))
        .inspect_err(|_| drop(fs::remove_file(&temporary)))?;
    remove_leftovers(path);
    Ok(())
}

fn is_leftover(entry: &DirEntry, prefix: &str) -> bool {
    let name = entry.file_name();
    let middle = name.to_str().and_then(|text| text.strip_prefix(prefix)?.strip_suffix(".tmp"));
    let mut parts = middle.unwrap_or_default().split('.');
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let named = match (parts.next(), parts.next(), parts.next()) {
        (Some(process), Some(number), None) => digits(process) && digits(number),
        _ => false,
    };
    named
        && entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > LEFTOVER_AGE))
}

// Removing a leftover is best effort: one that cannot be removed now is tried again by the next
// write.
fn remove_leftovers(path: &Path) {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return };
    let Ok(entries) = fs::read_dir(folder) else { return };
    let prefix = format!("{}.", name.to_string_lossy());
    for entry in entries.filter_map(Result::ok) {
        if is_leftover(&entry, &prefix) {
            drop(fs::remove_file(entry.path()));
        }
    }
}

fn temporary_beside(path: &Path) -> PathBuf {
    let number = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);
    let mut name = OsString::from(path);
    name.push(format!(".{}.{number}.tmp", process::id()));
    PathBuf::from(name)
}

fn written<F>(path: &Path, write: F) -> io::Result<()>
where
    F: FnOnce(&mut BufWriter<File>) -> io::Result<()>,
{
    let mut writer = BufWriter::new(File::create(path)?);
    write(&mut writer)?;
    writer.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()
}
