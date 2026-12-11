use alloc::sync::Arc;
use core::time::Duration;

use super::indexer::{BUSY_POLL, Indexer};
use super::jobs::{Listed, Update};
use super::notes::{Notes, Topic};
use super::results::{Change, Results};
use crate::domain::bits::Bits;
use crate::domain::settings::Settings;
use crate::domain::snapshot::{self, Snapshot};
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
    usable: bool,
}

impl Controller {
    pub(crate) fn apply_settings(&mut self, settings: Settings) -> Result<(), StoreError> {
        let outcome = self.store.save(&self.settings, &settings);
        let next = match &outcome {
            Ok(()) => settings,
            Err(StoreError::Changed { current, path: _ }) => current.clone(),
            Err(_) => return outcome,
        };
        let rescan = !self.usable || !self.settings.scans_like(&next);
        self.settings = next;
        self.usable = true;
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
        let loaded = store.load();
        let usable = loaded.is_ok();
        let settings = loaded.unwrap_or_else(|error| {
            notes.put(Topic::Settings, unusable(&error));
            Settings::default()
        });
        let started = if usable { indexer.start(&settings, true) } else { Ok(()) };
        if let Err(message) = started {
            notes.put(Topic::Scan, message);
        }
        let unreadable = Arc::from([]);
        Self { indexer, notes, results: Results::new(), settings, store, unreadable, usable }
    }

    pub(crate) fn notes(&self) -> impl Iterator<Item = &str> {
        self.notes.lines()
    }

    pub(crate) fn poll(&mut self, now: Duration) -> Option<Duration> {
        while let Some(update) = self.indexer.next(now) {
            shown(update, &mut self.results, &mut self.notes, &mut self.unreadable);
        }
        if !self.usable {
            return None;
        }
        let listed = Listed::new(Arc::clone(self.results.snapshot()), Arc::clone(&self.unreadable));
        self.indexer.tick(now, &self.settings, &listed).unwrap_or_else(|message| {
            self.notes.put(Topic::Scan, message);
            Some(BUSY_POLL)
        })
    }

    // A settings file that did not load is read again first: until it loads, nothing is indexed.
    pub(crate) fn rescan(&mut self) {
        if !self.usable {
            match self.store.load() {
                Ok(settings) => self.settings = settings,
                Err(error) => return self.notes.put(Topic::Settings, unusable(&error)),
            }
            self.usable = true;
            self.notes.clear(Topic::Settings);
        }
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

// Default settings would index every drive, so a file that does not load stops indexing.
fn unusable(error: &StoreError) -> String {
    format!("{error}; nothing is indexed until it loads; then click Rescan")
}

// The folders of the snapshot the scan could not read, by slot.
fn marked(snapshot: &Snapshot, paths: &[String]) -> Bits {
    let mut found = Bits::default();
    for id in snapshot::located(snapshot, paths) {
        found.insert(id.slot());
    }
    found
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
            let marked = marked(&snapshot, &now_unreadable);
            results.replace(snapshot, (change, marked));
            *unreadable = now_unreadable.into();
        }
        Update::Found { snapshot, fresh: _, unreadable: now_unreadable } => {
            let marked = marked(&snapshot, &now_unreadable);
            results.replace(snapshot, (Change::Fresh, marked));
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
