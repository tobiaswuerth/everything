use core::sync::atomic::{AtomicU64, Ordering};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::process;

#[cfg(test)]
mod tests;

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

pub(crate) fn replace<F>(path: &Path, write: F) -> io::Result<()>
where
    F: FnOnce(&mut BufWriter<File>) -> io::Result<()>,
{
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    let temporary = temporary_beside(path);
    written(&temporary, write)
        .and_then(|()| fs::rename(&temporary, path))
        .inspect_err(|_| drop(fs::remove_file(&temporary)))?;
    remove_leftovers(path);
    Ok(())
}

fn is_leftover(name: &str, prefix: &str, own: &str) -> bool {
    let middle = name.strip_prefix(prefix).and_then(|rest| rest.strip_suffix(".tmp"));
    let mut parts = middle.unwrap_or_default().split('.');
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(process), Some(number), None) => digits(process) && digits(number) && process != own,
        _ => false,
    }
}

// Removing a leftover is best effort: one that cannot be removed now is tried again by the next
// write.
fn remove_leftovers(path: &Path) {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return };
    let Ok(entries) = fs::read_dir(folder) else { return };
    let prefix = format!("{}.", name.to_string_lossy());
    let own = process::id().to_string();
    for entry in entries.filter_map(Result::ok) {
        if is_leftover(&entry.file_name().to_string_lossy(), &prefix, &own) {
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
