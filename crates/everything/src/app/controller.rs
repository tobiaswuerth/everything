use core::time::Duration;

use super::indexer::{Indexer, Spawner, Update};
use super::results::Results;
use crate::domain::settings::Settings;
use crate::system::cache::IndexCache;
use crate::system::store::{SettingsStore, StoreError};

#[cfg(test)]
mod tests;

const BUSY_POLL: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub(crate) struct Controller {
    finished: Option<Duration>,
    indexer: Indexer,
    message: Option<String>,
    results: Results,
    settings: Settings,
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
            self.rescan();
        }
        outcome
    }

    pub(crate) const fn indexer(&self) -> &Indexer {
        &self.indexer
    }

    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    pub(crate) fn new(
        store: SettingsStore,
        cache: IndexCache,
        spawner: Box<dyn Spawner>,
        name_limit: u32,
    ) -> Self {
        let (settings, message) = match store.load() {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error.to_string())),
        };
        let mut indexer = Indexer::new(cache, spawner, name_limit);
        let failure = indexer.start(&settings, true).err();
        Self {
            finished: None,
            indexer,
            message: failure.or(message),
            results: Results::new(),
            settings,
            store,
            unreadable: Vec::new(),
        }
    }

    pub(crate) fn poll(&mut self, now: Duration) -> Option<Duration> {
        while let Some(update) = self.indexer.next() {
            if update.ends_scan() {
                self.finished = Some(now);
            }
            match update {
                Update::Failed(message) | Update::Problem(message) => self.message = Some(message),
                Update::Found { catalog, fresh: _, unreadable } => {
                    self.results.replace_catalog(catalog);
                    self.unreadable = unreadable;
                }
            }
        }
        if self.indexer.busy() {
            return Some(BUSY_POLL);
        }
        let due = self.finished?.saturating_add(self.settings.rescan_interval()?);
        if now < due {
            return Some(due.saturating_sub(now));
        }
        self.finished = Some(now);
        self.rescan();
        Some(BUSY_POLL)
    }

    pub(crate) fn rescan(&mut self) {
        if let Err(message) = self.indexer.start(&self.settings, false) {
            self.message = Some(message);
        }
    }

    pub(crate) const fn results(&self) -> &Results {
        &self.results
    }

    pub(crate) const fn results_mut(&mut self) -> &mut Results {
        &mut self.results
    }

    pub(crate) const fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(crate) fn unreadable(&self) -> &[String] {
        &self.unreadable
    }
}
