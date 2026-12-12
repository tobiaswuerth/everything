use alloc::sync::Arc;
use core::iter;
use core::time::Duration;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::clock::Clock;
use super::jobs::{self, Job, Listed, Plan, Relisting, Spawner, Update};
use super::live::{Due, Live};
use super::notes::Topic;
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::settings::Settings;
use crate::system::cache::IndexCache;
use crate::system::roots::roots_or_drives;
use crate::system::scan::{Progress, Scanner};
use crate::system::watch::Watcher;

pub(crate) const BUSY_POLL: Duration = Duration::from_millis(100);
const STOPPED: &str = "the scan stopped unexpectedly; click Rescan to try again";

#[derive(Debug)]
struct Running {
    full: bool,
    progress: Arc<Progress>,
    scanning: bool,
    updates: Receiver<Update>,
}

impl Running {
    fn launch(
        spawner: &dyn Spawner,
        jobs: Vec<Job>,
        full: bool,
        progress: Arc<Progress>,
        updates: Receiver<Update>,
    ) -> Result<Self, String> {
        for job in jobs {
            spawner.spawn(job).map_err(|error| format!("could not start the scan: {error}"))?;
        }
        Ok(Self { full, progress, scanning: true, updates })
    }
}

#[derive(Debug)]
pub(crate) struct Indexer {
    cache: IndexCache,
    clock: Arc<dyn Clock>,
    live: Live,
    name_limit: u32,
    rules: ExcludeRules,
    running: Option<Running>,
    scanner: Arc<dyn Scanner>,
    spawner: Box<dyn Spawner>,
    watcher: Box<dyn Watcher>,
}

impl Indexer {
    fn admit(
        running: &mut Running,
        live: &mut Live,
        update: Update,
        now: Duration,
    ) -> Option<Update> {
        let scanning = running.scanning;
        running.scanning = scanning && !update.ends_scan();
        if scanning && running.full && update.ends_scan() {
            live.scanned(now);
        }
        match update {
            Update::Changed { snapshot: _, renumbering: _, unreadable: _, took } => {
                live.relisted(took);
            }
            Update::Problem(Topic::Live, _) => live.lose(),
            Update::Found { snapshot: _, fresh: _, unreadable: _ }
            | Update::Problem(_, _)
            | Update::Started(_) => {}
        }
        (scanning || !update.about_saved_index()).then_some(update)
    }

    pub(crate) const fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub(crate) const fn follows_everything(&self) -> bool {
        self.live.follows_everything()
    }

    // Where the index comes from (its file, and the scanner of the folders it holds), what runs
    // its jobs, what reports changes, the clock, and the longest a name may be.
    pub(crate) fn new(
        (cache, scanner): (IndexCache, Arc<dyn Scanner>),
        spawner: Box<dyn Spawner>,
        watcher: Box<dyn Watcher>,
        clock: Arc<dyn Clock>,
        name_limit: u32,
    ) -> Self {
        let (live, rules, running) = (Live::default(), ExcludeRules::default(), None);
        Self { cache, clock, live, name_limit, rules, running, scanner, spawner, watcher }
    }

    pub(crate) fn next(&mut self, now: Duration) -> Option<Update> {
        loop {
            let running = self.running.as_mut()?;
            let update = match running.updates.try_recv() {
                Ok(update) => update,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) if running.scanning => {
                    let topic = if running.full { Topic::Scan } else { Topic::Live };
                    Update::Problem(topic, STOPPED.to_owned())
                }
                Err(TryRecvError::Disconnected) => {
                    self.running = None;
                    return None;
                }
            };
            if let Some(shown) = Self::admit(running, &mut self.live, update, now) {
                return Some(shown);
            }
        }
    }

    fn relist(&mut self, changes: Changes, listed: &Listed) -> Result<(), String> {
        let (sender, updates) = mpsc::channel();
        let progress = Arc::new(Progress::default());
        let rules = self.rules.clone();
        let relisting = Relisting::new(listed.clone(), changes, self.name_limit, rules);
        let clock = Arc::clone(&self.clock);
        let job = jobs::relist(relisting, clock, Arc::clone(&progress), sender);
        let running = Running::launch(self.spawner.as_ref(), vec![job], false, progress, updates)?;
        self.running = Some(running);
        Ok(())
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
        jobs::send(
            &sender,
            Update::Started(followed(self.watcher.as_ref(), &mut self.live, &roots)),
        );
        let key = settings.scan_key();
        let limit = self.name_limit;
        let loading =
            load.then(|| jobs::load(self.cache.clone(), key.clone(), limit, sender.clone()));
        let progress = Arc::new(Progress::default());
        let plan = Plan::new(self.cache.clone(), key, limit, roots, rules);
        let scanning = jobs::scan(plan, Arc::clone(&self.scanner), Arc::clone(&progress), sender);
        let jobs = loading.into_iter().chain(iter::once(scanning)).collect();
        let running = Running::launch(self.spawner.as_ref(), jobs, true, progress, updates)?;
        self.running = Some(running);
        Ok(())
    }

    pub(crate) fn tick(
        &mut self,
        now: Duration,
        settings: &Settings,
        listed: &Listed,
    ) -> Result<Option<Duration>, String> {
        if self.busy() {
            self.live.wait(now, self.scanned().is_some());
            return Ok(Some(BUSY_POLL));
        }
        let started = match self.live.due(now, settings.rescan_interval()) {
            Due::Idle => return Ok(None),
            Due::Wait(wait) => return Ok(Some(wait)),
            Due::Rescan => self.start(settings, false),
            Due::Relist(changes) => self.relist(changes, listed),
        };
        started.map(|()| Some(BUSY_POLL)).inspect_err(|_| self.live.refused(now))
    }
}

impl Drop for Indexer {
    fn drop(&mut self) {
        if let Some(running) = self.running.as_ref() {
            running.progress.cancel();
        }
    }
}

fn followed(watcher: &dyn Watcher, live: &mut Live, roots: &[PathBuf]) -> Vec<String> {
    match watcher.watch(roots) {
        Ok(watching) => {
            let (feed, problems) = watching.into_parts();
            live.follow(feed, problems.is_empty());
            problems
        }
        Err(problem) => {
            live.unfollow();
            vec![problem]
        }
    }
}
