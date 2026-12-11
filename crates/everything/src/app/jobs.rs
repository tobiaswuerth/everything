use alloc::sync::Arc;
use core::fmt;
use core::time::Duration;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use rayon::ThreadPool;

use super::clock::Clock;
use super::notes::Topic;
use super::unreadable::Scope;
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::index::Index;
use crate::domain::merge::{self, Renumbering};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::system::cache::IndexCache;
use crate::system::scan::{self, Progress, Scanner};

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
        Self::with_handler(|thread| {
            thread::Builder::new().spawn(move || thread.run()).map(|_detached| ())
        })
    }

    // The handler starts each thread of the pool; the pool is not built when one cannot start.
    fn with_handler<H>(handler: H) -> io::Result<Self>
    where
        H: FnMut(rayon::ThreadBuilder) -> io::Result<()>,
    {
        let builder = rayon::ThreadPoolBuilder::new().spawn_handler(handler);
        let pool = builder.build().map_err(io::Error::other)?;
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
    Changed {
        snapshot: Arc<Snapshot>,
        renumbering: Option<Renumbering>,
        unreadable: Vec<String>,
        took: Duration,
    },
    Found {
        snapshot: Arc<Snapshot>,
        fresh: bool,
        unreadable: Vec<String>,
    },
    Problem(Topic, String),
    Started(Vec<String>),
}

impl Update {
    pub(crate) const fn about_saved_index(&self) -> bool {
        matches!(
            self,
            Self::Found { snapshot: _, fresh: false, unreadable: _ }
                | Self::Problem(Topic::Load, _)
        )
    }

    pub(crate) const fn ends_scan(&self) -> bool {
        matches!(
            self,
            Self::Changed { snapshot: _, renumbering: _, unreadable: _, took: _ }
                | Self::Found { snapshot: _, fresh: true, unreadable: _ }
                | Self::Problem(Topic::Scan | Topic::Live, _)
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Listed {
    snapshot: Arc<Snapshot>,
    unreadable: Arc<[String]>,
}

impl Listed {
    pub(crate) const fn new(snapshot: Arc<Snapshot>, unreadable: Arc<[String]>) -> Self {
        Self { snapshot, unreadable }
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
    listed: Listed,
    rules: ExcludeRules,
}

impl Relisting {
    pub(crate) const fn new(
        listed: Listed,
        changes: Changes,
        limit: u32,
        rules: ExcludeRules,
    ) -> Self {
        Self { changes, limit, listed, rules }
    }
}

type Relisted = (Snapshot, Option<Renumbering>, Vec<String>);

pub(crate) fn load(cache: IndexCache, key: String, limit: u32, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let update = match cache.load(&key, limit) {
            Ok(None) => return,
            Ok(Some(report)) => {
                let (index, unreadable) = report.into_parts();
                let snapshot = shown(index, limit);
                Update::Found { snapshot, fresh: false, unreadable }
            }
            Err(error) => Update::Problem(
                Topic::Load,
                format!("the saved index was not used, the scan rebuilds it: {error}"),
            ),
        };
        send(&sender, update);
    })
}

pub(crate) fn relist(
    relisting: Relisting,
    clock: Arc<dyn Clock>,
    progress: Arc<Progress>,
    sender: Sender<Update>,
) -> Job {
    Box::new(move || {
        let began = clock.now();
        let update = match relisted(&relisting, &progress) {
            Ok((next, renumbering, unreadable)) => Update::Changed {
                snapshot: Arc::new(next),
                renumbering,
                unreadable,
                took: clock.now().saturating_sub(began),
            },
            Err(error) => Update::Problem(Topic::Live, format!("the live update failed: {error}")),
        };
        send(&sender, update);
    })
}

fn relisted(relisting: &Relisting, progress: &Progress) -> Result<Relisted, String> {
    let Relisting { changes, limit, listed, rules } = relisting;
    let before = &listed.snapshot;
    let found = scan::relist::relist(before, changes, rules, progress, *limit)
        .map_err(|error| error.to_string())?;
    let (folders, unread) = found.into_parts();
    let (next, renumbering) =
        merge::live(before, folders, *limit).map_err(|error| error.to_string())?;
    let unreadable = Scope::new(before, &next, changes).refreshed(&listed.unreadable, unread);
    Ok((next, renumbering, unreadable))
}

pub(crate) fn scan(
    plan: Plan,
    scanner: Arc<dyn Scanner>,
    progress: Arc<Progress>,
    sender: Sender<Update>,
) -> Job {
    Box::new(move || {
        let found = scanner.scan(&plan.roots, &plan.rules, &progress, plan.limit);
        let (index, unreadable) = match found {
            Ok(report) => report.into_parts(),
            Err(error) => return send(&sender, Update::Problem(Topic::Scan, error.to_string())),
        };
        let snapshot = shown(index, plan.limit);
        let saved = Arc::clone(&snapshot);
        send(&sender, Update::Found { snapshot, fresh: true, unreadable: unreadable.clone() });
        if let Err(error) = plan.cache.save(&plan.key, saved.main().index(), &unreadable) {
            let message = format!("the index could not be saved: {error}");
            send(&sender, Update::Problem(Topic::Save, message));
        }
    })
}

pub(crate) fn send(sender: &Sender<Update>, update: Update) {
    let _: Option<()> = sender.send(update).ok();
}

fn shown(index: Index, limit: u32) -> Arc<Snapshot> {
    Arc::new(Snapshot::new(Arc::new(Catalog::prepared(index)), limit))
}
