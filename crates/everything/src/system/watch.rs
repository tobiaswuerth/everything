use core::fmt;
use std::ffi::{OsStr, OsString};
use std::fs::{self, Metadata};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

use notify::event::{CreateKind, EventKind, ModifyKind, RenameMode};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher as _};

use super::wake::Wake;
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
    changes: Receiver<Changes>,
}

impl Feed for NotifyFeed {
    fn drain(&self) -> Changes {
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
        let wake = self.wake.clone();
        let followed = roots.to_vec();
        let mut watcher =
            notify::recommended_watcher(move |event| forward(&sender, &wake, &followed, event))
                .map_err(unavailable)?;
        let problems = roots
            .iter()
            .filter_map(|root| {
                let error = watcher.watch(root, RecursiveMode::Recursive).err()?;
                Some(refused(root, &error))
            })
            .collect();
        Ok(Watching::new(Box::new(NotifyFeed { changes, _watcher: watcher }), problems))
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
                let path = long_form(&reported);
                if arrived { Changes::arrival(path) } else { Changes::entry(&path) }
            };
            event.paths.into_iter().map(change).collect()
        }
        Ok(_) | Err(_) => Changes::lost(),
    }
}

fn forward(sender: &Sender<Changes>, wake: &Wake, roots: &[PathBuf], event: notify::Result<Event>) {
    let _: Option<()> = sender.send(change_of(event, roots)).ok();
    wake.wake();
}

// Windows may report a folder by its 8.3 alias (PROGRA~1), which the index does not know. The
// alias is matched to the sibling with the same times; a real name or an ambiguous match stays.
fn long_form(path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    for part in path.components() {
        let name = part.as_os_str();
        let aliased = matches!(part, Component::Normal(_)) && name.to_string_lossy().contains('~');
        let long = aliased.then(|| long_name(&resolved, name)).flatten();
        resolved.push(long.as_deref().unwrap_or(name));
    }
    resolved
}

fn long_name(folder: &Path, alias: &OsStr) -> Option<OsString> {
    let wanted = stamp(&fs::metadata(folder.join(alias)).ok()?)?;
    let mut entries = fs::read_dir(folder).ok()?.filter_map(Result::ok);
    let mut found = Vec::new();
    for entry in entries.by_ref() {
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        if entry.file_name() == alias && !is_link {
            return None;
        }
        let same = fs::metadata(entry.path()).ok().and_then(|meta| stamp(&meta)) == Some(wanted);
        if same && entry.file_name() != alias {
            found.push(entry.file_name());
        }
    }
    let only = found.pop()?;
    found.is_empty().then_some(only)
}

fn stamp(meta: &Metadata) -> Option<(SystemTime, SystemTime, bool)> {
    Some((meta.created().ok()?, meta.modified().ok()?, meta.is_dir()))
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
