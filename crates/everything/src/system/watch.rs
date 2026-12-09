use alloc::collections::BTreeSet;
use core::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher as _};

use super::wake::Wake;

#[cfg(test)]
mod tests;

#[derive(Debug)]
enum Change {
    Folders(Vec<PathBuf>),
    Overflow,
}

pub(crate) type Changes = (BTreeSet<PathBuf>, bool);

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
    changes: Receiver<Change>,
}

impl Feed for NotifyFeed {
    fn drain(&self) -> Changes {
        drained(self.changes.try_iter())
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
        let mut watcher = notify::recommended_watcher(move |event| forward(&sender, &wake, event))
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

fn change_of(outcome: notify::Result<Event>) -> Change {
    match outcome {
        Ok(event) if !event.need_rescan() => {
            Change::Folders(event.paths.iter().map(|path| folder_of(path)).collect())
        }
        Ok(_) | Err(_) => Change::Overflow,
    }
}

fn drained<I>(changes: I) -> Changes
where
    I: IntoIterator<Item = Change>,
{
    changes.into_iter().fold((BTreeSet::new(), false), |(mut folders, overflowed), change| {
        match change {
            Change::Folders(paths) => {
                folders.extend(paths);
                (folders, overflowed)
            }
            Change::Overflow => (folders, true),
        }
    })
}

fn folder_of(path: &Path) -> PathBuf {
    path.parent().unwrap_or(path).to_path_buf()
}

fn forward(sender: &Sender<Change>, wake: &Wake, event: notify::Result<Event>) {
    let _: Option<()> = sender.send(change_of(event)).ok();
    wake.wake();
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
