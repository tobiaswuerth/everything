mod live;
mod rescans;

use core::cell::Cell;
use core::time::Duration;
use std::fs;
use std::io;
use std::path::Path;

use super::Controller;
use crate::app::indexer::Indexer;
use crate::app::jobs::{Job, Spawner};
use crate::domain::index::{IndexBuilder, MAX_NAME_BYTES, Meta};
use crate::domain::settings::{Settings, SettingsDraft, Theme};
use crate::system::cache::IndexCache;
use crate::system::store::SettingsStore;
use crate::test_support::{FakeWatcher, HeldSpawner, InlineSpawner, tree, write_file};

#[derive(Debug)]
struct DroppingSpawner;

impl Spawner for DroppingSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        drop(job);
        Ok(())
    }
}

#[derive(Debug)]
struct FailsAfterFirst {
    held: HeldSpawner,
    started: Cell<u8>,
}

impl FailsAfterFirst {
    fn new(held: &HeldSpawner) -> Self {
        Self { held: held.clone(), started: Cell::new(0) }
    }
}

impl Spawner for FailsAfterFirst {
    fn spawn(&self, job: Job) -> io::Result<()> {
        if self.started.get() >= 2 {
            return Err(io::Error::other("no threads left"));
        }
        self.started.set(self.started.get().saturating_add(1));
        self.held.spawn(job)
    }
}

#[derive(Debug)]
struct FailingSpawner;

impl Spawner for FailingSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        drop(job);
        Err(io::Error::other("no threads left"))
    }
}

fn settings(root: &Path, names: &str) -> Settings {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = root.display().to_string();
    *draft.exclude_names_mut() = names.to_owned();
    draft.parse().expect("valid")
}

fn store_with(dir: &Path, settings: &Settings) -> SettingsStore {
    let store = SettingsStore::in_dir(&dir.join("appdata"));
    store.save(&Settings::default(), settings).expect("saves");
    store
}

fn cache(dir: &Path) -> IndexCache {
    IndexCache::in_dir(&dir.join("appdata"))
}

fn indexer<S>(data: &Path, spawner: S, limit: u32) -> Indexer
where
    S: Spawner + 'static,
{
    watched(data, spawner, &FakeWatcher::default(), limit)
}

fn watched<S>(data: &Path, spawner: S, watcher: &FakeWatcher, limit: u32) -> Indexer
where
    S: Spawner + 'static,
{
    Indexer::new(cache(data), Box::new(spawner), Box::new(watcher.clone()), limit)
}

fn polled(controller: &mut Controller) {
    let _wait = controller.poll(Duration::ZERO);
}

fn names(controller: &Controller) -> Vec<String> {
    let results = controller.results();
    let mut names: Vec<String> =
        results.rows().iter().map(|&id| results.catalog().index().name(id).to_owned()).collect();
    names.sort();
    names
}

#[test]
fn the_configured_roots_are_scanned_on_start() {
    let data = tree(&["files/a.txt", "files/skip.tmp"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), "*.tmp"));
    let mut controller =
        Controller::new(store, indexer(data.path(), InlineSpawner, MAX_NAME_BYTES));
    assert_eq!(controller.indexer().scanned(), Some(1));
    polled(&mut controller);
    assert_eq!(controller.indexer().scanned(), None);
    assert_eq!(
        names(&controller),
        [data.path().join("files").display().to_string(), "a.txt".to_owned()]
    );
    assert_eq!(controller.unreadable().len(), 0);
    assert_eq!(controller.message(), None);
    polled(&mut controller);
    assert_eq!(names(&controller).len(), 2);
}

#[test]
fn applied_settings_are_saved_and_rescanned() {
    let data = tree(&["files/a.txt", "files/b.log"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let mut controller =
        Controller::new(store.clone(), indexer(data.path(), InlineSpawner, MAX_NAME_BYTES));
    polled(&mut controller);
    controller.results_mut().set_query("a");
    let updated = settings(&root, "*.log");
    controller.apply_settings(updated.clone()).expect("applies");
    polled(&mut controller);
    assert_eq!(controller.settings(), &updated);
    assert_eq!(store.load().expect("loads"), updated);
    assert_eq!(names(&controller), [root.display().to_string(), "a.txt".to_owned()]);
}

#[test]
fn settings_that_cannot_be_saved_are_not_applied() {
    let data = tree(&["files/a.txt", "appdata"]);
    let store = SettingsStore::in_dir(&data.path().join("appdata").join("everything"));
    let first = settings(&data.path().join("files"), "");
    let mut controller =
        Controller::new(store, indexer(data.path(), HeldSpawner::default(), MAX_NAME_BYTES));
    assert!(controller.apply_settings(first).is_err());
    assert_eq!(controller.settings(), &Settings::default());
}

#[test]
fn a_running_scan_reports_progress_until_its_result_arrives() {
    let data = tree(&["files/a.txt"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let spawner = HeldSpawner::default();
    let mut controller = Controller::new(store, indexer(data.path(), spawner, MAX_NAME_BYTES));
    polled(&mut controller);
    assert_eq!(controller.indexer().scanned(), Some(0));
    assert_eq!(names(&controller).len(), 0);
}

#[test]
fn a_scan_that_cannot_start_or_dies_says_so() {
    let data = tree(&["files/"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let failing =
        Controller::new(store.clone(), indexer(data.path(), FailingSpawner, MAX_NAME_BYTES));
    assert_eq!(failing.message(), Some("could not start the scan: no threads left"));
    assert_eq!(failing.indexer().scanned(), None);
    let mut dropped = Controller::new(store, indexer(data.path(), DroppingSpawner, MAX_NAME_BYTES));
    polled(&mut dropped);
    assert_eq!(dropped.message(), Some("the scan stopped unexpectedly; change a setting to retry"));
    assert_eq!(dropped.indexer().scanned(), None);
}

#[test]
fn a_full_index_is_reported_instead_of_partial_results() {
    let data = tree(&["files/a-long-enough-name.txt"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let mut controller = Controller::new(store, indexer(data.path(), InlineSpawner, 8));
    polled(&mut controller);
    assert!(controller.message().is_some_and(|message| message.starts_with("the index is full")));
    assert_eq!(names(&controller).len(), 0);
}

#[test]
fn broken_settings_files_are_reported_and_defaults_used() {
    let data = tree(&["appdata/settings.toml"]);
    let store = SettingsStore::in_dir(&data.path().join("appdata"));
    let controller =
        Controller::new(store, indexer(data.path(), HeldSpawner::default(), MAX_NAME_BYTES));
    assert!(controller.message().is_some_and(|message| message.contains("fix or delete it")));
    assert_eq!(controller.settings(), &Settings::default());
}

#[test]
fn invalid_patterns_in_the_file_stop_the_scan_with_a_message() {
    let data = tree(&[]);
    let path = data.path().join("appdata").join("settings.toml");
    write_file(&path, b"exclude_names = [\"[\"]\n");
    let store = SettingsStore::in_dir(&data.path().join("appdata"));
    let controller = Controller::new(store, indexer(data.path(), InlineSpawner, MAX_NAME_BYTES));
    assert!(controller.message().is_some_and(|message| message.starts_with("invalid pattern")));
    assert_eq!(controller.indexer().scanned(), None);
}

#[test]
fn a_newer_scan_replaces_one_still_running() {
    let data = tree(&["files/a.txt", "files/b.log"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), MAX_NAME_BYTES));
    controller.apply_settings(settings(&root, "*.log")).expect("applies");
    spawner.run_all();
    polled(&mut controller);
    assert_eq!(names(&controller), [root.display().to_string(), "a.txt".to_owned()]);
}

#[test]
fn changing_only_the_theme_saves_without_rescanning() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store.clone(), indexer(data.path(), spawner.clone(), MAX_NAME_BYTES));
    let mut draft = SettingsDraft::new(controller.settings());
    *draft.theme_mut() = Theme::Dark;
    controller.apply_settings(draft.parse().expect("valid")).expect("applies");
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(2 jobs)", "loading and scanning");
    assert_eq!(store.load().expect("loads").theme(), Theme::Dark);
    controller.apply_settings(settings(&root, "*.log")).expect("applies");
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(3 jobs)", "a scan, without loading");
}

#[test]
fn settings_fixed_by_hand_while_running_are_adopted_instead_of_overwritten() {
    let data = tree(&["files/a.txt"]);
    let path = data.path().join("appdata").join("settings.toml");
    write_file(&path, b"roots = [\"unclosed\"\n");
    let store = SettingsStore::in_dir(&data.path().join("appdata"));
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store.clone(), indexer(data.path(), spawner.clone(), MAX_NAME_BYTES));
    fs::remove_file(&path).expect("the user removes the broken file");
    let fixed = settings(&data.path().join("files"), "*.log");
    store.save(&Settings::default(), &fixed).expect("and writes a fixed one");
    let before = fs::read(&path).expect("fixed file");
    let mut draft = SettingsDraft::new(controller.settings());
    *draft.theme_mut() = Theme::Dark;
    let error = controller.apply_settings(draft.parse().expect("valid")).expect_err("changed");
    assert!(error.to_string().contains("was changed by another program"), "{error}");
    assert_eq!(controller.settings(), &fixed);
    assert_eq!(fs::read(&path).expect("kept"), before);
    assert_eq!(controller.message(), None);
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(3 jobs)", "the fixed roots are scanned");
}

fn scanned_once(data: &Path, root: &Path) -> SettingsStore {
    let store = store_with(data, &settings(root, ""));
    let mut first = Controller::new(store.clone(), indexer(data, InlineSpawner, MAX_NAME_BYTES));
    polled(&mut first);
    fs::remove_file(root.join("old.txt")).expect("removed after the first run");
    write_file(&root.join("new.txt"), b"");
    store
}

fn listed(root: &Path, file: &str) -> [String; 2] {
    [root.display().to_string(), file.to_owned()]
}

#[test]
fn a_saved_index_is_listed_until_the_scan_replaces_it_and_saves_it_again() {
    let data = tree(&["files/old.txt"]);
    let root = data.path().join("files");
    let store = scanned_once(data.path(), &root);
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), MAX_NAME_BYTES));
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), listed(&root, "old.txt"));
    assert_eq!(controller.indexer().scanned(), Some(0));
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), listed(&root, "new.txt"));
    assert!(!controller.indexer().busy());
    let key = settings(&root, "").scan_key();
    let saved = cache(data.path()).load(&key, MAX_NAME_BYTES).expect("loads").expect("saved");
    let (index, _) = saved.into_parts();
    assert!(index.ids().any(|id| index.name(id) == "new.txt"));
}

#[test]
fn a_saved_index_that_arrives_after_the_scan_is_ignored() {
    let data = tree(&["files/old.txt"]);
    let root = data.path().join("files");
    let store = scanned_once(data.path(), &root);
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), MAX_NAME_BYTES));
    spawner.run(1);
    polled(&mut controller);
    assert!(controller.indexer().busy(), "the load job is still running");
    assert_eq!(controller.indexer().scanned(), None);
    let mut stale = IndexBuilder::new(MAX_NAME_BYTES);
    let top = stale.push(None, &root.display().to_string(), Meta::dir(0)).expect("fits");
    let _old = stale.push(Some(top), "stale.txt", Meta::file(0, 0)).expect("fits");
    let key = settings(&root, "").scan_key();
    cache(data.path()).save(&key, &stale.finish(), &[]).expect("an older index");
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), listed(&root, "new.txt"));
    assert!(!controller.indexer().busy());
}

#[test]
fn a_saved_index_for_other_settings_is_ignored() {
    let data = tree(&["files/old.txt"]);
    let root = data.path().join("files");
    let store = scanned_once(data.path(), &root);
    store.save(&settings(&root, ""), &settings(&root, "*.log")).expect("saves");
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), MAX_NAME_BYTES));
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), Vec::<String>::new());
    assert_eq!(controller.message(), None);
}

#[test]
fn a_damaged_saved_index_is_reported_and_replaced_by_the_scan() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    write_file(&data.path().join("appdata").join("index.bin"), b"garbage");
    let mut controller =
        Controller::new(store, indexer(data.path(), InlineSpawner, MAX_NAME_BYTES));
    polled(&mut controller);
    let message = controller.message().unwrap_or_default();
    assert!(message.starts_with("the saved index was not used, the scan rebuilds it: "));
    assert!(message.contains("is damaged"), "{message}");
    assert_eq!(names(&controller), listed(&root, "a.txt"));
    let key = settings(&root, "").scan_key();
    assert!(cache(data.path()).load(&key, MAX_NAME_BYTES).expect("rebuilt").is_some());
}

#[test]
fn an_index_that_cannot_be_saved_is_reported() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    fs::create_dir_all(data.path().join("appdata").join("index.bin")).expect("blocked");
    let mut controller =
        Controller::new(store, indexer(data.path(), InlineSpawner, MAX_NAME_BYTES));
    polled(&mut controller);
    let message = controller.message().unwrap_or_default();
    assert!(message.starts_with("the index could not be saved: could not access "), "{message}");
    assert_eq!(names(&controller), listed(&root, "a.txt"));
}
