use alloc::sync::Arc;
use core::iter;
use core::time::Duration;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::jobs::{self, Job, Plan, Relisting, Spawner, Update};
use super::live::{Due, Live};
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::settings::Settings;
use crate::domain::snapshot::Snapshot;
use crate::system::cache::IndexCache;
use crate::system::roots::roots_or_drives;
use crate::system::scan::Progress;
use crate::system::watch::Watcher;

pub(crate) const BUSY_POLL: Duration = Duration::from_millis(100);
const STOPPED: &str = "the scan stopped unexpectedly; change a setting to retry";

#[derive(Debug)]
struct Running {
    full: bool,
    progress: Arc<Progress>,
    scanning: bool,
    updates: Receiver<Update>,
}

#[derive(Debug)]
pub(crate) struct Indexer {
    cache: IndexCache,
    live: Live,
    name_limit: u32,
    rules: ExcludeRules,
    running: Option<Running>,
    spawner: Box<dyn Spawner>,
    watcher: Box<dyn Watcher>,
}

impl Indexer {
    fn admit(&mut self, update: Update, now: Duration) -> Option<Update> {
        let running = self.running.as_mut()?;
        let scanning = running.scanning;
        running.scanning = scanning && !update.ends_scan();
        if scanning && running.full && update.ends_scan() {
            self.live.scanned(now);
        }
        if !running.full && matches!(update, Update::Failed(_)) {
            self.live.lose();
        }
        (scanning || !update.is_saved_index()).then_some(update)
    }

    pub(crate) const fn busy(&self) -> bool {
        self.running.is_some()
    }

    fn follow(&mut self, roots: &[PathBuf]) -> Vec<String> {
        match self.watcher.watch(roots) {
            Ok(watching) => {
                let (feed, problems) = watching.into_parts();
                self.live.follow(feed, problems.is_empty());
                problems
            }
            Err(problem) => {
                self.live.unfollow();
                vec![problem]
            }
        }
    }

    fn launch(
        &mut self,
        jobs: Vec<Job>,
        full: bool,
        progress: Arc<Progress>,
        updates: Receiver<Update>,
    ) -> Result<(), String> {
        for job in jobs {
            self.spawner
                .spawn(job)
                .map_err(|error| format!("could not start the scan: {error}"))?;
        }
        self.running = Some(Running { full, progress, scanning: true, updates });
        Ok(())
    }

    pub(crate) fn new(
        cache: IndexCache,
        spawner: Box<dyn Spawner>,
        watcher: Box<dyn Watcher>,
        name_limit: u32,
    ) -> Self {
        let (live, rules) = (Live::default(), ExcludeRules::default());
        Self { cache, live, name_limit, rules, running: None, spawner, watcher }
    }

    pub(crate) fn next(&mut self, now: Duration) -> Option<Update> {
        loop {
            let running = self.running.as_mut()?;
            let update = match running.updates.try_recv() {
                Ok(update) => update,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) if running.scanning => {
                    Update::Failed(STOPPED.to_owned())
                }
                Err(TryRecvError::Disconnected) => {
                    self.running = None;
                    return None;
                }
            };
            if let Some(shown) = self.admit(update, now) {
                return Some(shown);
            }
        }
    }

    fn relist(&mut self, changes: Changes, snapshot: &Arc<Snapshot>) -> Result<(), String> {
        let (sender, updates) = mpsc::channel();
        let progress = Arc::new(Progress::default());
        let rules = self.rules.clone();
        let relisting = Relisting::new(Arc::clone(snapshot), changes, self.name_limit, rules);
        let job = jobs::relist(relisting, Arc::clone(&progress), sender);
        self.launch(vec![job], false, progress, updates)
    }

    pub(crate) fn scanned(&self) -> Option<u64> {
        self.running
            .as_ref()
            .filter(|running| running.scanning && running.full)
            .map(|running| running.progress.entries())
    }

    pub(crate) fn start(&mut self, settings: &Settings, load: bool) -> Result<(), String> {
        if let Some(previous) = self.running.take() {
            previous.progress.cancel();
        }
        let rules = settings.rules().map_err(|error| {
            self.live.unfollow();
            error.to_string()
        })?;
        self.rules = rules.clone();
        let roots = roots_or_drives(settings.roots());
        let (sender, updates) = mpsc::channel();
        for problem in self.follow(&roots) {
            jobs::send(&sender, Update::Problem(problem));
        }
        let key = settings.scan_key();
        let limit = self.name_limit;
        let loading =
            load.then(|| jobs::load(self.cache.clone(), key.clone(), limit, sender.clone()));
        let progress = Arc::new(Progress::default());
        let plan = Plan::new(self.cache.clone(), key, limit, roots, rules);
        let scanning = jobs::scan(plan, Arc::clone(&progress), sender);
        self.launch(
            loading.into_iter().chain(iter::once(scanning)).collect(),
            true,
            progress,
            updates,
        )
    }

    pub(crate) fn tick(
        &mut self,
        now: Duration,
        settings: &Settings,
        snapshot: &Arc<Snapshot>,
    ) -> Result<Option<Duration>, String> {
        if self.busy() {
            self.live.wait(now, self.scanned().is_some());
            return Ok(Some(BUSY_POLL));
        }
        match self.live.due(now, settings.rescan_interval()) {
            Due::Idle => Ok(None),
            Due::Wait(wait) => Ok(Some(wait)),
            Due::Rescan => self.start(settings, false).map(|()| Some(BUSY_POLL)),
            Due::Relist(changes) => self.relist(changes, snapshot).map(|()| Some(BUSY_POLL)),
        }
    }
}

impl Drop for Indexer {
    fn drop(&mut self) {
        if let Some(running) = self.running.as_ref() {
            running.progress.cancel();
        }
    }
}
