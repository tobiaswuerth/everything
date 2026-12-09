use alloc::sync::Arc;
use core::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use rayon::ThreadPool;

use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::index::Index;
use crate::domain::merge::{self, Renumbering};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::system::cache::IndexCache;
use crate::system::scan::{self, Progress};

#[cfg(test)]
mod tests;

pub(crate) type Job = Box<dyn FnOnce() + Send>;

pub(crate) trait Spawner: fmt::Debug {
    fn spawn(&self, job: Job) -> io::Result<()>;
}

// Background jobs get a pool of their own: rayon serves work from outside a pool last, so the
// window's parallel searches would otherwise wait for a running scan.
#[derive(Clone, Debug)]
pub(crate) struct ThreadSpawner(Arc<ThreadPool>);

impl ThreadSpawner {
    pub(crate) fn new() -> io::Result<Self> {
        let pool = rayon::ThreadPoolBuilder::new().build().map_err(io::Error::other)?;
        Ok(Self(Arc::new(pool)))
    }
}

impl Spawner for ThreadSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        let pool = Arc::clone(&self.0);
        thread::Builder::new()
            .name("scan".to_owned())
            .spawn(move || pool.install(job))
            .map(|_detached| ())
    }
}

#[derive(Debug)]
pub(crate) enum Update {
    Changed { snapshot: Arc<Snapshot>, renumbering: Option<Renumbering>, unreadable: Vec<String> },
    Failed(String),
    Found { snapshot: Arc<Snapshot>, fresh: bool, unreadable: Vec<String> },
    Problem(String),
}

impl Update {
    pub(crate) const fn ends_scan(&self) -> bool {
        matches!(
            self,
            Self::Changed { snapshot: _, renumbering: _, unreadable: _ }
                | Self::Failed(_)
                | Self::Found { snapshot: _, fresh: true, unreadable: _ }
        )
    }

    pub(crate) const fn is_saved_index(&self) -> bool {
        matches!(self, Self::Found { snapshot: _, fresh: false, unreadable: _ })
    }
}

#[derive(Debug)]
pub(crate) struct Plan {
    cache: IndexCache,
    key: String,
    limit: u32,
    roots: Vec<PathBuf>,
    rules: ExcludeRules,
}

impl Plan {
    pub(crate) const fn new(
        cache: IndexCache,
        key: String,
        limit: u32,
        roots: Vec<PathBuf>,
        rules: ExcludeRules,
    ) -> Self {
        Self { cache, key, limit, roots, rules }
    }
}

#[derive(Debug)]
pub(crate) struct Relisting {
    changes: Changes,
    limit: u32,
    rules: ExcludeRules,
    snapshot: Arc<Snapshot>,
}

impl Relisting {
    pub(crate) const fn new(
        snapshot: Arc<Snapshot>,
        changes: Changes,
        limit: u32,
        rules: ExcludeRules,
    ) -> Self {
        Self { changes, limit, rules, snapshot }
    }
}

pub(crate) fn load(cache: IndexCache, key: String, limit: u32, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let update = match cache.load(&key, limit) {
            Ok(None) => return,
            Ok(Some(report)) => {
                let (index, unreadable) = report.into_parts();
                let snapshot = shown(index, limit);
                Update::Found { snapshot, fresh: false, unreadable }
            }
            Err(error) => Update::Problem(format!(
                "the saved index was not used, the scan rebuilds it: {error}"
            )),
        };
        send(&sender, update);
    })
}

pub(crate) fn relist(relisting: Relisting, progress: Arc<Progress>, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let Relisting { changes, limit, rules, snapshot } = relisting;
        let update = scan::relist::relist(&snapshot, &changes, &rules, &progress, limit)
            .map_err(|error| error.to_string())
            .and_then(|found| {
                let (folders, unreadable) = found.into_parts();
                let merged = merge::live(&snapshot, folders, limit);
                merged
                    .map(|(next, renumbering)| (next, renumbering, unreadable))
                    .map_err(|error| error.to_string())
            })
            .map_or_else(
                |error| Update::Failed(format!("the live update failed: {error}")),
                |(next, renumbering, unreadable)| Update::Changed {
                    snapshot: Arc::new(next),
                    renumbering,
                    unreadable,
                },
            );
        send(&sender, update);
    })
}

pub(crate) fn scan(plan: Plan, progress: Arc<Progress>, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let found = scan::scan(&plan.roots, &plan.rules, &progress, plan.limit);
        let (index, unreadable) = match found {
            Ok(report) => report.into_parts(),
            Err(error) => return send(&sender, Update::Failed(error.to_string())),
        };
        let snapshot = shown(index, plan.limit);
        let saved = Arc::clone(&snapshot);
        send(&sender, Update::Found { snapshot, fresh: true, unreadable: unreadable.clone() });
        if let Err(error) = plan.cache.save(&plan.key, saved.main().index(), &unreadable) {
            send(&sender, Update::Problem(format!("the index could not be saved: {error}")));
        }
    })
}

pub(crate) fn send(sender: &Sender<Update>, update: Update) {
    let _: Option<()> = sender.send(update).ok();
}

fn shown(index: Index, limit: u32) -> Arc<Snapshot> {
    Arc::new(Snapshot::new(Arc::new(Catalog::prepared(index)), limit))
}
