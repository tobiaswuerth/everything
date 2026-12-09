use alloc::sync::Arc;
use core::fmt;
use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use super::results::Results;
use crate::domain::order::Catalog;
use crate::domain::settings::Settings;
use crate::system::roots::roots_or_drives;
use crate::system::scan::{Progress, ScanError, ScanReport, scan};
use crate::system::store::{SettingsStore, StoreError};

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
struct RunningScan {
    outcome: Receiver<Result<ScanReport, ScanError>>,
    progress: Arc<Progress>,
}

#[derive(Debug)]
pub(crate) struct Controller {
    message: Option<String>,
    name_limit: u32,
    results: Results,
    scan: Option<RunningScan>,
    settings: Settings,
    spawner: Box<dyn Spawner>,
    store: SettingsStore,
    unreadable: Vec<String>,
}

impl Controller {
    pub(crate) fn apply_settings(&mut self, settings: Settings) -> Result<(), StoreError> {
        let outcome = self.store.save(&self.settings, &settings);
        let next = match &outcome {
            Ok(()) => settings,
            Err(StoreError::Changed { current, path: _ }) => current.clone(),
            Err(_) => return outcome,
        };
        let rescan = !self.settings.scans_like(&next);
        self.settings = next;
        self.message = None;
        if rescan {
            self.start_scan();
        }
        outcome
    }

    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    pub(crate) fn new(store: SettingsStore, spawner: Box<dyn Spawner>, name_limit: u32) -> Self {
        let (settings, message) = match store.load() {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error.to_string())),
        };
        let mut controller = Self {
            message,
            name_limit,
            results: Results::new(),
            scan: None,
            settings,
            spawner,
            store,
            unreadable: Vec::new(),
        };
        controller.start_scan();
        controller
    }

    pub(crate) fn poll(&mut self) {
        let Some(running) = self.scan.as_ref() else {
            return;
        };
        match running.outcome.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(report)) => {
                let (index, unreadable) = report.into_parts();
                self.results.replace_catalog(Catalog::new(index));
                self.unreadable = unreadable;
            }
            Ok(Err(error)) => self.message = Some(error.to_string()),
            Err(TryRecvError::Disconnected) => {
                self.message =
                    Some("the scan stopped unexpectedly; change a setting to retry".to_owned());
            }
        }
        self.scan = None;
    }

    pub(crate) const fn results(&self) -> &Results {
        &self.results
    }

    pub(crate) const fn results_mut(&mut self) -> &mut Results {
        &mut self.results
    }

    pub(crate) fn scanned(&self) -> Option<u64> {
        self.scan.as_ref().map(|running| running.progress.entries())
    }

    pub(crate) const fn settings(&self) -> &Settings {
        &self.settings
    }

    fn start_scan(&mut self) {
        if let Some(previous) = self.scan.take() {
            previous.progress.cancel();
        }
        let rules = match self.settings.rules() {
            Ok(rules) => rules,
            Err(error) => {
                self.message = Some(error.to_string());
                return;
            }
        };
        let roots = roots_or_drives(self.settings.roots());
        let limit = self.name_limit;
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        let (sender, outcome) = mpsc::channel();
        let job: Job = Box::new(move || {
            let _: Option<()> = sender.send(scan(&roots, &rules, &shared, limit)).ok();
        });
        match self.spawner.spawn(job) {
            Ok(()) => self.scan = Some(RunningScan { outcome, progress }),
            Err(error) => self.message = Some(format!("could not start the scan: {error}")),
        }
    }

    pub(crate) fn unreadable(&self) -> &[String] {
        &self.unreadable
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        if let Some(running) = self.scan.as_ref() {
            running.progress.cancel();
        }
    }
}
