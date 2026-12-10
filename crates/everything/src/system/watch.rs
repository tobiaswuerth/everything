use alloc::sync::Arc;
use core::fmt;
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirEntry, Metadata};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

use notify::event::{CreateKind, EventKind, ModifyKind, RenameMode};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher as _};
use same_file::Handle;

use super::wake::{Doorbell, Wake};
use crate::domain::changes::Changes;

#[cfg(test)]
mod tests;

pub(crate) trait Feed: fmt::Debug {
    fn drain(&self) -> Changes;
}

pub(crate) trait Watcher: fmt::Debug {
    fn watch(&self, roots: &[PathBuf]) -> Result<Watching, String>;
}

#[derive(Debug)]
pub(crate) struct Watching {
    feed: Box<dyn Feed>,
    problems: Vec<String>,
}

impl Watching {
    pub(crate) fn into_parts(self) -> (Box<dyn Feed>, Vec<String>) {
        (self.feed, self.problems)
    }

    pub(crate) fn new(feed: Box<dyn Feed>, problems: Vec<String>) -> Self {
        Self { feed, problems }
    }
}

#[derive(Debug)]
struct NotifyFeed {
    _watcher: RecommendedWatcher,
    bell: Arc<Doorbell>,
    changes: Receiver<Changes>,
}

impl Feed for NotifyFeed {
    // Answered before draining, so a change sent during the drain wakes the window once more
    // rather than waiting unseen.
    fn drain(&self) -> Changes {
        self.bell.answer();
        self.changes.try_iter().collect()
    }
}

#[derive(Debug)]
pub(crate) struct NotifyWatcher {
    wake: Wake,
}

impl NotifyWatcher {
    pub(crate) const fn new(wake: Wake) -> Self {
        Self { wake }
    }
}

impl Watcher for NotifyWatcher {
    fn watch(&self, roots: &[PathBuf]) -> Result<Watching, String> {
        let (sender, changes) = mpsc::channel();
        let bell = Arc::new(Doorbell::new(self.wake.clone()));
        let ringer = Arc::clone(&bell);
        let followed = roots.to_vec();
        let mut watcher =
            notify::recommended_watcher(move |event| forward(&sender, &ringer, &followed, event))
                .map_err(unavailable)?;
        let problems = roots
            .iter()
            .filter_map(|root| {
                let error = watcher.watch(root, RecursiveMode::Recursive).err()?;
                Some(refused(root, &error))
            })
            .collect();
        Ok(Watching::new(Box::new(NotifyFeed { bell, changes, _watcher: watcher }), problems))
    }
}

fn arrives(kind: EventKind) -> bool {
    match kind {
        EventKind::Create(made) => made != CreateKind::File,
        EventKind::Modify(ModifyKind::Name(renamed)) => renamed != RenameMode::From,
        EventKind::Any
        | EventKind::Access(_)
        | EventKind::Modify(_)
        | EventKind::Remove(_)
        | EventKind::Other => false,
    }
}

fn change_of(outcome: notify::Result<Event>, roots: &[PathBuf]) -> Changes {
    match outcome {
        Ok(event)
            if !event.need_rescan() && !event.paths.iter().any(|path| roots.contains(path)) =>
        {
            let arrived = arrives(event.kind);
            let change = |reported: PathBuf| {
                let path = long_form(&reported, roots);
                if arrived { Changes::arrival(path) } else { Changes::entry(&path) }
            };
            event.paths.into_iter().map(change).collect()
        }
        Ok(_) | Err(_) => Changes::lost(),
    }
}

fn forward(
    sender: &Sender<Changes>,
    bell: &Doorbell,
    roots: &[PathBuf],
    event: notify::Result<Event>,
) {
    let _: Option<()> = sender.send(change_of(event, roots)).ok();
    bell.ring();
}

// Windows may report a folder by its 8.3 alias (PROGRA~1), which the index does not know. Below
// the watched root, a name shaped like a generated alias is replaced by the folder's own name; the
// root stays as configured, as the index holds it so.
fn long_form(path: &Path, roots: &[PathBuf]) -> PathBuf {
    let below = roots.iter().find_map(|root| Some((root, path.strip_prefix(root).ok()?)));
    let Some((root, rest)) = below else { return path.to_path_buf() };
    let mut resolved = root.clone();
    for part in rest {
        let long = is_alias(&part.to_string_lossy()).then(|| long_name(&resolved, part));
        resolved.push(long.flatten().as_deref().unwrap_or(part));
    }
    resolved
}

fn is_alias(name: &str) -> bool {
    let (base, extension) = name.split_once('.').unwrap_or((name, ""));
    let Some((stem, number)) = base.rsplit_once('~') else { return false };
    let short = |text: &str| {
        text.chars().all(|sign| {
            sign.is_ascii_uppercase() || sign.is_ascii_digit() || "!#$%&'()-@^_`{}".contains(sign)
        })
    };
    let numbered = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    numbered
        && !stem.is_empty()
        && base.len() <= 8
        && extension.len() <= 3
        && short(stem)
        && short(extension)
}

// The file system's own alias lookup needs unsafe code, so an alias is matched to the sibling that
// is the same file. Only siblings created at the same moment are opened to compare.
fn long_name(folder: &Path, alias: &OsStr) -> Option<OsString> {
    let aliased = folder.join(alias);
    let wanted = stamp(&fs::symlink_metadata(&aliased).ok()?)?;
    let target = Handle::from_path(&aliased).ok()?;
    let entries = fs::read_dir(folder).ok()?.filter_map(Result::ok);
    let same = |entry: &DirEntry| {
        let created_together = entry.metadata().ok().and_then(|meta| stamp(&meta)) == Some(wanted);
        created_together && Handle::from_path(entry.path()).is_ok_and(|handle| handle == target)
    };
    let name = entries.filter(same).map(|entry| entry.file_name()).next()?;
    (name != alias).then_some(name)
}

fn stamp(meta: &Metadata) -> Option<(SystemTime, bool, bool)> {
    let kind = meta.file_type();
    Some((meta.created().ok()?, kind.is_dir(), kind.is_symlink()))
}

fn refused(root: &Path, error: &notify::Error) -> String {
    format!("live updates are off for {}: {error}", root.display())
}

fn unavailable<E>(error: E) -> String
where
    E: fmt::Display,
{
    format!("live updates are off: {error}")
}
