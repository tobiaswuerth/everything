use alloc::sync::Arc;
use core::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use crate::domain::filter::ExcludeRules;
use crate::domain::merge::{Renumbering, merged};
use crate::domain::order::Catalog;
use crate::system::cache::IndexCache;
use crate::system::scan::{self, Progress};

#[cfg(test)]
mod tests;

pub(crate) type Job = Box<dyn FnOnce() + Send>;

pub(crate) trait Spawner: fmt::Debug {
    fn spawn(&self, job: Job) -> io::Result<()>;
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ThreadSpawner;

impl Spawner for ThreadSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        thread::Builder::new().name("scan".to_owned()).spawn(job).map(|_detached| ())
    }
}

#[derive(Debug)]
pub(crate) enum Update {
    Changed { catalog: Arc<Catalog>, renumbering: Renumbering },
    Failed(String),
    Found { catalog: Arc<Catalog>, fresh: bool, unreadable: Vec<String> },
    Problem(String),
}

impl Update {
    pub(crate) const fn ends_scan(&self) -> bool {
        matches!(
            self,
            Self::Changed { catalog: _, renumbering: _ }
                | Self::Failed(_)
                | Self::Found { catalog: _, fresh: true, unreadable: _ }
        )
    }

    pub(crate) const fn is_saved_index(&self) -> bool {
        matches!(self, Self::Found { catalog: _, fresh: false, unreadable: _ })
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
    catalog: Arc<Catalog>,
    folders: Vec<PathBuf>,
    limit: u32,
    rules: ExcludeRules,
}

impl Relisting {
    pub(crate) const fn new(
        catalog: Arc<Catalog>,
        folders: Vec<PathBuf>,
        limit: u32,
        rules: ExcludeRules,
    ) -> Self {
        Self { catalog, folders, limit, rules }
    }
}

pub(crate) fn load(cache: IndexCache, key: String, limit: u32, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let update = match cache.load(&key, limit) {
            Ok(None) => return,
            Ok(Some(report)) => {
                let (index, unreadable) = report.into_parts();
                let catalog = Arc::new(Catalog::prepared(index));
                Update::Found { catalog, fresh: false, unreadable }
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
        let Relisting { catalog, folders, limit, rules } = relisting;
        let index = catalog.index();
        let update = scan::relist::relist(index, &folders, &rules, &progress, limit)
            .map_err(|error| error.to_string())
            .and_then(|fresh| merged(index, fresh, limit).map_err(|error| error.to_string()))
            .map_or_else(
                |error| Update::Failed(format!("the live update failed: {error}")),
                |(updated, renumbering)| Update::Changed {
                    catalog: Arc::new(Catalog::prepared(updated)),
                    renumbering,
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
        let catalog = Arc::new(Catalog::prepared(index));
        let shown = Arc::clone(&catalog);
        send(
            &sender,
            Update::Found { catalog: shown, fresh: true, unreadable: unreadable.clone() },
        );
        if let Err(error) = plan.cache.save(&plan.key, catalog.index(), &unreadable) {
            send(&sender, Update::Problem(format!("the index could not be saved: {error}")));
        }
    })
}

pub(crate) fn send(sender: &Sender<Update>, update: Update) {
    let _: Option<()> = sender.send(update).ok();
}
