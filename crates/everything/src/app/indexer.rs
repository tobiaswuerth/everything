use alloc::sync::Arc;
use core::{fmt, iter};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use crate::domain::filter::ExcludeRules;
use crate::domain::order::Catalog;
use crate::domain::settings::Settings;
use crate::system::cache::IndexCache;
use crate::system::roots::roots_or_drives;
use crate::system::scan::{Progress, scan};

const STOPPED: &str = "the scan stopped unexpectedly; change a setting to retry";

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
    Failed(String),
    Found { catalog: Arc<Catalog>, fresh: bool, unreadable: Vec<String> },
    Problem(String),
}

impl Update {
    pub(crate) const fn ends_scan(&self) -> bool {
        matches!(self, Self::Failed(_) | Self::Found { catalog: _, fresh: true, unreadable: _ })
    }

    const fn is_saved_index(&self) -> bool {
        matches!(self, Self::Found { catalog: _, fresh: false, unreadable: _ })
    }
}

#[derive(Debug)]
struct Plan {
    cache: IndexCache,
    key: String,
    limit: u32,
    roots: Vec<PathBuf>,
    rules: ExcludeRules,
}

#[derive(Debug)]
struct RunningScan {
    progress: Arc<Progress>,
    scanning: bool,
    updates: Receiver<Update>,
}

#[derive(Debug)]
pub(crate) struct Indexer {
    cache: IndexCache,
    name_limit: u32,
    running: Option<RunningScan>,
    spawner: Box<dyn Spawner>,
}

impl Indexer {
    pub(crate) const fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub(crate) fn new(cache: IndexCache, spawner: Box<dyn Spawner>, name_limit: u32) -> Self {
        Self { cache, name_limit, running: None, spawner }
    }

    pub(crate) fn next(&mut self) -> Option<Update> {
        loop {
            let running = self.running.as_mut()?;
            let update = match running.updates.try_recv() {
                Ok(update) => update,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    let stopped = running.scanning;
                    self.running = None;
                    return stopped.then(|| Update::Failed(STOPPED.to_owned()));
                }
            };
            let scanning = running.scanning;
            running.scanning = scanning && !update.ends_scan();
            if scanning || !update.is_saved_index() {
                return Some(update);
            }
        }
    }

    pub(crate) fn scanned(&self) -> Option<u64> {
        self.running
            .as_ref()
            .filter(|running| running.scanning)
            .map(|running| running.progress.entries())
    }

    pub(crate) fn start(&mut self, settings: &Settings, load: bool) -> Result<(), String> {
        if let Some(previous) = self.running.take() {
            previous.progress.cancel();
        }
        let rules = settings.rules().map_err(|error| error.to_string())?;
        let key = settings.scan_key();
        let (sender, updates) = mpsc::channel();
        let loading = load
            .then(|| load_job(self.cache.clone(), key.clone(), self.name_limit, sender.clone()));
        let roots = roots_or_drives(settings.roots());
        let plan = Plan { cache: self.cache.clone(), key, limit: self.name_limit, roots, rules };
        let progress = Arc::new(Progress::default());
        let scanning = scan_job(plan, Arc::clone(&progress), sender);
        for job in loading.into_iter().chain(iter::once(scanning)) {
            self.spawner
                .spawn(job)
                .map_err(|error| format!("could not start the scan: {error}"))?;
        }
        self.running = Some(RunningScan { progress, scanning: true, updates });
        Ok(())
    }
}

impl Drop for Indexer {
    fn drop(&mut self) {
        if let Some(running) = self.running.as_ref() {
            running.progress.cancel();
        }
    }
}

fn load_job(cache: IndexCache, key: String, limit: u32, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let update = match cache.load(&key, limit) {
            Ok(None) => return,
            Ok(Some(report)) => {
                let (index, unreadable) = report.into_parts();
                Update::Found { catalog: Arc::new(Catalog::new(index)), fresh: false, unreadable }
            }
            Err(error) => Update::Problem(format!(
                "the saved index was not used, the scan rebuilds it: {error}"
            )),
        };
        send(&sender, update);
    })
}

fn scan_job(plan: Plan, progress: Arc<Progress>, sender: Sender<Update>) -> Job {
    Box::new(move || {
        let (index, unreadable) = match scan(&plan.roots, &plan.rules, &progress, plan.limit) {
            Ok(report) => report.into_parts(),
            Err(error) => return send(&sender, Update::Failed(error.to_string())),
        };
        let catalog = Arc::new(Catalog::new(index));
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

fn send(sender: &Sender<Update>, update: Update) {
    let _: Option<()> = sender.send(update).ok();
}
