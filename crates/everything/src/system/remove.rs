use core::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::win32;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Removal {
    Permanent,
    Recycle,
}

pub(crate) trait Remover: fmt::Debug + Send + Sync {
    // Deletes the paths, none of which lies inside another; the error says how many are left.
    fn remove(&self, paths: &[PathBuf], how: Removal) -> io::Result<()>;
}

#[derive(Debug)]
pub(crate) struct ShellRemover;

impl Remover for ShellRemover {
    // Only a path the shell reads as exactly this entry is passed on. What is still there
    // afterwards was not deleted, whatever the shell answered: an item the user kept when Windows
    // asked, or one that another program holds open.
    fn remove(&self, paths: &[PathBuf], how: Removal) -> io::Result<()> {
        let (named, unnamed): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.iter().cloned().partition(|path| exact(path));
        let result = win32::delete(&named, how == Removal::Recycle);
        let kept = named.iter().filter(|path| win32::verbatim(path).symlink_metadata().is_ok());
        let left = kept.count().saturating_add(unnamed.len());
        if left == 0 {
            return Ok(());
        }
        let total = paths.len();
        let note = if unnamed.is_empty() {
            String::new()
        } else {
            let count = unnamed.len();
            format!(
                "; {count} could not be named to the shell exactly, such as a name that ends in a dot or a space"
            )
        };
        Err(io::Error::other(format!(
            "{left} of {total} items were not deleted (the shell answered {result:#x}{note})"
        )))
    }
}

// Whether the shell reads the path as this entry and no other: Windows drops a final dot or space
// from each name, so `dot.` would name its sibling `dot`; the shell expands wildcards; a path
// without its drive and root is completed from the current folder; and `.`, `..` and `/` are
// resolved by the shell but not by the check of what is left, which must name the same entry.
fn exact(path: &Path) -> bool {
    let plain = |part: Component<'_>| match part {
        Component::Normal(name) => {
            let text = name.to_string_lossy();
            !text.ends_with(['.', ' ']) && !text.contains(['*', '?'])
        }
        Component::Prefix(_) | Component::RootDir => true,
        Component::CurDir | Component::ParentDir => false,
    };
    let spelled: PathBuf = path.components().collect();
    path.is_absolute() && spelled.as_os_str() == path.as_os_str() && path.components().all(plain)
}
