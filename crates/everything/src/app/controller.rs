use alloc::sync::Arc;
use core::time::Duration;

use super::indexer::{BUSY_POLL, Indexer};
use super::jobs::Update;
use super::results::{Change, Results};
use crate::domain::settings::Settings;
use crate::system::store::{SettingsStore, StoreError};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(crate) struct Controller {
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

    pub(crate) fn new(store: SettingsStore, mut indexer: Indexer) -> Self {
        let (settings, message) = match store.load() {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error.to_string())),
        };
        let failure = indexer.start(&settings, true).err();
        Self {
            indexer,
            message: failure.or(message),
            results: Results::new(),
            settings,
            store,
            unreadable: Vec::new(),
        }
    }

    pub(crate) fn poll(&mut self, now: Duration) -> Option<Duration> {
        while let Some(update) = self.indexer.next(now) {
            match update {
                Update::Changed { snapshot, renumbering, unreadable } => {
                    let change = renumbering.as_ref().map_or(Change::Live, Change::Renumbered);
                    self.results.replace(snapshot, change);
                    self.unreadable.extend(unreadable);
                    self.unreadable.sort_unstable();
                    self.unreadable.dedup();
                }
                Update::Failed(message) | Update::Problem(message) => self.message = Some(message),
                Update::Found { snapshot, fresh: _, unreadable } => {
                    self.results.replace(snapshot, Change::Fresh);
                    self.unreadable = unreadable;
                }
            }
        }
        let snapshot = Arc::clone(self.results.snapshot());
        self.indexer.tick(now, &self.settings, &snapshot).unwrap_or_else(|message| {
            self.message = Some(message);
            Some(BUSY_POLL)
        })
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
