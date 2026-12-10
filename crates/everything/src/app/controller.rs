use alloc::sync::Arc;
use core::time::Duration;

use super::indexer::{BUSY_POLL, Indexer};
use super::jobs::{Listed, Update};
use super::notes::{Notes, Topic};
use super::results::{Change, Results};
use crate::domain::settings::Settings;
use crate::system::store::{SettingsStore, StoreError};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(crate) struct Controller {
    indexer: Indexer,
    notes: Notes<Topic>,
    results: Results,
    settings: Settings,
    store: SettingsStore,
    unreadable: Arc<[String]>,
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
        self.notes.clear(Topic::Settings);
        if rescan {
            self.rescan();
        }
        outcome
    }

    pub(crate) const fn indexer(&self) -> &Indexer {
        &self.indexer
    }

    pub(crate) fn new(store: SettingsStore, mut indexer: Indexer) -> Self {
        let mut notes = Notes::default();
        let settings = store.load().unwrap_or_else(|error| {
            notes.put(Topic::Settings, error.to_string());
            Settings::default()
        });
        if let Err(message) = indexer.start(&settings, true) {
            notes.put(Topic::Scan, message);
        }
        let unreadable = Arc::from([]);
        Self { indexer, notes, results: Results::new(), settings, store, unreadable }
    }

    pub(crate) fn notes(&self) -> impl Iterator<Item = &str> {
        self.notes.lines()
    }

    pub(crate) fn poll(&mut self, now: Duration) -> Option<Duration> {
        while let Some(update) = self.indexer.next(now) {
            shown(update, &mut self.results, &mut self.notes, &mut self.unreadable);
        }
        let listed = Listed::new(Arc::clone(self.results.snapshot()), Arc::clone(&self.unreadable));
        self.indexer.tick(now, &self.settings, &listed).unwrap_or_else(|message| {
            self.notes.put(Topic::Scan, message);
            Some(BUSY_POLL)
        })
    }

    pub(crate) fn rescan(&mut self) {
        if let Err(message) = self.indexer.start(&self.settings, false) {
            self.notes.put(Topic::Scan, message);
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

fn shown(
    update: Update,
    results: &mut Results,
    notes: &mut Notes<Topic>,
    unreadable: &mut Arc<[String]>,
) {
    match update {
        Update::Changed { snapshot, renumbering, unreadable: now_unreadable, took: _ } => {
            let change = renumbering.as_ref().map_or(Change::Live, Change::Renumbered);
            results.replace(snapshot, change);
            *unreadable = now_unreadable.into();
        }
        Update::Found { snapshot, fresh: _, unreadable: now_unreadable } => {
            results.replace(snapshot, Change::Fresh);
            *unreadable = now_unreadable.into();
            notes.clear(Topic::Load);
            notes.clear(Topic::Save);
        }
        Update::Problem(topic, message) => notes.put(topic, message),
        Update::Started(problems) => {
            notes.set(Topic::Watch, problems);
            notes.clear(Topic::Scan);
            notes.clear(Topic::Live);
        }
    }
}
