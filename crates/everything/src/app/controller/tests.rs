mod live;
mod notes;
mod pacing;
mod rescans;
mod saved;
mod unreadable;

use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::Cell;
use core::time::Duration;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Controller;
use crate::app::indexer::Indexer;
use crate::app::jobs::{Job, Spawner};
use crate::domain::index::NAMES_BUDGET;
use crate::domain::settings::{Settings, SettingsDraft, Theme};
use crate::system::cache::IndexCache;
use crate::system::scan::DiskScanner;
use crate::system::store::SettingsStore;
use crate::test_support::{
    FailingSpawner, FakeClock, FakeWatcher, HeldSpawner, InlineSpawner, tree, write_file,
};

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

#[derive(Clone, Copy, Debug)]
enum Mode {
    Drop,
    Fail,
    Hold,
}

#[derive(Clone, Debug)]
struct Switched {
    held: HeldSpawner,
    mode: Rc<Cell<Mode>>,
}

impl Switched {
    fn new(mode: Mode) -> Self {
        Self { held: HeldSpawner::default(), mode: Rc::new(Cell::new(mode)) }
    }

    fn switch(&self, mode: Mode) {
        self.mode.set(mode);
    }
}

impl Spawner for Switched {
    fn spawn(&self, job: Job) -> io::Result<()> {
        match self.mode.get() {
            Mode::Drop => DroppingSpawner.spawn(job),
            Mode::Fail => FailingSpawner.spawn(job),
            Mode::Hold => self.held.spawn(job),
        }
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
    timed(data, spawner, watcher, &FakeClock::default(), limit)
}

fn timed<S>(
    data: &Path,
    spawner: S,
    watcher: &FakeWatcher,
    clock: &FakeClock,
    limit: u32,
) -> Indexer
where
    S: Spawner + 'static,
{
    let shared = Arc::new(clock.clone());
    Indexer::new(
        (cache(data), Arc::new(DiskScanner)),
        Box::new(spawner),
        Box::new(watcher.clone()),
        shared,
        limit,
    )
}

fn polled(controller: &mut Controller) {
    let _wait = controller.poll(Duration::ZERO);
}

fn notes(controller: &Controller) -> Vec<&str> {
    controller.notes().collect()
}

fn names(controller: &Controller) -> Vec<String> {
    let results = controller.results();
    let mut names: Vec<String> =
        results.rows().iter().map(|&id| results.snapshot().name(id).to_owned()).collect();
    names.sort();
    names
}

#[test]
fn the_configured_roots_are_scanned_on_start() {
    let data = tree(&["files/a.txt", "files/skip.tmp"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), "*.tmp"));
    let mut controller = Controller::new(store, indexer(data.path(), InlineSpawner, NAMES_BUDGET));
    assert_eq!(controller.indexer().scanned(), Some(1));
    polled(&mut controller);
    assert_eq!(controller.indexer().scanned(), None);
    assert_eq!(
        names(&controller),
        [data.path().join("files").display().to_string(), "a.txt".to_owned()]
    );
    assert_eq!(controller.unreadable().len(), 0);
    assert_eq!(notes(&controller), Vec::<&str>::new());
    polled(&mut controller);
    assert_eq!(names(&controller).len(), 2);
}

// The shell names a path to delete only in this spelling (issue #36).
#[test]
fn a_folder_written_with_slashes_and_dots_is_indexed_as_windows_spells_it() {
    let data = tree(&["files/a.txt"]);
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = format!("{}/other/../files/.", data.path().display()).replace('\\', "/");
    let store = store_with(data.path(), &draft.parse().expect("valid"));
    let mut controller = Controller::new(store, indexer(data.path(), InlineSpawner, NAMES_BUDGET));
    polled(&mut controller);
    let results = controller.results();
    let mut paths: Vec<String> =
        results.rows().iter().map(|&id| results.snapshot().path(id)).collect();
    paths.sort();
    let root = data.path().join("files");
    assert_eq!(paths, [root.display().to_string(), root.join("a.txt").display().to_string()]);
}

#[test]
fn applied_settings_are_saved_and_rescanned() {
    let data = tree(&["files/a.txt", "files/b.log"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let mut controller =
        Controller::new(store.clone(), indexer(data.path(), InlineSpawner, NAMES_BUDGET));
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
        Controller::new(store, indexer(data.path(), HeldSpawner::default(), NAMES_BUDGET));
    assert!(controller.apply_settings(first).is_err());
    assert_eq!(controller.settings(), &Settings::default());
}

#[test]
fn a_running_scan_reports_progress_until_its_result_arrives() {
    let data = tree(&["files/a.txt"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let spawner = HeldSpawner::default();
    let mut controller = Controller::new(store, indexer(data.path(), spawner, NAMES_BUDGET));
    polled(&mut controller);
    assert_eq!(controller.indexer().scanned(), Some(0));
    assert_eq!(names(&controller).len(), 0);
}

#[test]
fn a_scan_that_cannot_start_or_dies_says_so() {
    let data = tree(&["files/"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let failing =
        Controller::new(store.clone(), indexer(data.path(), FailingSpawner, NAMES_BUDGET));
    assert_eq!(notes(&failing), ["could not start the scan: no threads left"]);
    assert_eq!(failing.indexer().scanned(), None);
    let mut dropped = Controller::new(store, indexer(data.path(), DroppingSpawner, NAMES_BUDGET));
    polled(&mut dropped);
    assert_eq!(notes(&dropped), ["the scan stopped unexpectedly; click Rescan to try again"]);
    assert_eq!(dropped.indexer().scanned(), None);
}

#[test]
fn a_full_index_is_reported_instead_of_partial_results() {
    let data = tree(&["files/a-long-enough-name.txt"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let mut controller = Controller::new(store, indexer(data.path(), InlineSpawner, 8));
    polled(&mut controller);
    assert!(notes(&controller).iter().any(|message| message.starts_with("the index is full")));
    assert_eq!(names(&controller).len(), 0);
}

#[test]
fn a_broken_settings_file_stops_indexing_until_it_loads_and_rescan_is_clicked() {
    let data = tree(&["appdata/settings.toml", "files/a.txt"]);
    let store = SettingsStore::in_dir(&data.path().join("appdata"));
    let (watcher, spawner) = (FakeWatcher::default(), HeldSpawner::default());
    let mut controller =
        Controller::new(store, watched(data.path(), spawner, &watcher, NAMES_BUDGET));
    let stopped = "nothing is indexed until it loads; then click Rescan";
    assert!(notes(&controller).iter().any(|message| message.contains("fix or delete it")));
    assert!(notes(&controller).iter().any(|message| message.contains(stopped)));
    let _wait = controller.poll(Duration::from_hours(24));
    assert!(!controller.indexer().busy(), "no drive is scanned with settings it could not read");
    assert_eq!(watcher.watched(), Vec::<Vec<PathBuf>>::new());
    controller.rescan();
    assert!(!controller.indexer().busy(), "still broken");
    let root = data.path().join("files");
    let fixed = format!("roots = ['{}']\n", root.display());
    write_file(&data.path().join("appdata").join("settings.toml"), fixed.as_bytes());
    controller.rescan();
    assert!(controller.indexer().busy(), "scanning what the file now names");
    let mut named = SettingsDraft::new(&Settings::default());
    *named.roots_mut() = root.display().to_string();
    assert_eq!(controller.settings(), &named.parse().expect("valid"));
    assert!(!notes(&controller).iter().any(|message| message.contains(stopped)));
}

#[test]
fn invalid_patterns_in_the_file_stop_the_scan_with_a_message() {
    let data = tree(&[]);
    let path = data.path().join("appdata").join("settings.toml");
    write_file(&path, b"exclude_names = [\"[\"]\n");
    let store = SettingsStore::in_dir(&data.path().join("appdata"));
    let controller = Controller::new(store, indexer(data.path(), InlineSpawner, NAMES_BUDGET));
    assert!(notes(&controller).iter().any(|message| message.starts_with("invalid pattern")));
    assert_eq!(controller.indexer().scanned(), None);
}

#[test]
fn a_newer_scan_replaces_one_still_running() {
    let data = tree(&["files/a.txt", "files/b.log"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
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
        Controller::new(store.clone(), indexer(data.path(), spawner.clone(), NAMES_BUDGET));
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
        Controller::new(store.clone(), indexer(data.path(), spawner.clone(), NAMES_BUDGET));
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
    assert_eq!(notes(&controller), Vec::<&str>::new());
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)", "only the fixed roots are scanned");
}

#[test]
fn a_settings_file_fixed_by_hand_resumes_indexing_even_when_it_scans_like_the_defaults() {
    let data = tree(&["files/a.txt"]);
    let path = data.path().join("appdata").join("settings.toml");
    write_file(&path, b"roots = [\"unclosed\"\n");
    let store = SettingsStore::in_dir(&data.path().join("appdata"));
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    fs::remove_file(&path).expect("the user deletes the broken file");
    let mut draft = SettingsDraft::new(controller.settings());
    *draft.theme_mut() = Theme::Dark;
    controller.apply_settings(draft.parse().expect("valid")).expect("saved");
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)", "indexing resumes");
    assert!(controller.indexer().busy());
}
