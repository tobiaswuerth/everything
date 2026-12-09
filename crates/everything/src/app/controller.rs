use super::indexer::{Indexer, Spawner, Update};
use super::results::Results;
use crate::domain::settings::Settings;
use crate::system::cache::IndexCache;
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
            self.start_scan(false);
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
        let mut controller = Self {
            indexer: Indexer::new(cache, spawner, name_limit),
            message,
            results: Results::new(),
            settings,
            store,
            unreadable: Vec::new(),
        };
        controller.start_scan(true);
        controller
    }

    pub(crate) fn poll(&mut self) {
        while let Some(update) = self.indexer.next() {
            match update {
                Update::Failed(message) | Update::Problem(message) => self.message = Some(message),
                Update::Found { catalog, fresh: _, unreadable } => {
                    self.results.replace_catalog(catalog);
                    self.unreadable = unreadable;
                }
            }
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

    fn start_scan(&mut self, load: bool) {
        if let Err(message) = self.indexer.start(&self.settings, load) {
            self.message = Some(message);
        }
    }

    pub(crate) fn unreadable(&self) -> &[String] {
        &self.unreadable
    }
}
