use alloc::sync::Arc;
use core::time::Duration;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::{Controller, Mode, Switched, cache, names, notes, settings, store_with, timed};
use crate::app::clock::Clock;
use crate::app::indexer::Indexer;
use crate::app::jobs::Spawner;
use crate::domain::index::NAMES_BUDGET;
use crate::system::scan::DiskScanner;
use crate::test_support::{FakeClock, FakeWatcher, HeldSpawner, tree};

const BUSY: Option<Duration> = Some(Duration::from_millis(100));
const NO_THREADS: &str = "could not start the scan: no threads left";

// Every reading is three seconds after the one before, so each live update takes three seconds.
#[derive(Debug, Default)]
struct Ticking(Mutex<Duration>);

impl Clock for Ticking {
    fn now(&self) -> Duration {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let read = *now;
        *now = read.saturating_add(seconds(3));
        read
    }
}

struct UnderWay {
    controller: Controller,
    root: PathBuf,
    spawner: HeldSpawner,
    watcher: FakeWatcher,
}

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

// A live update started at two seconds, held in the spawner until the test runs it.
fn under_way(data: &Path, clock: Arc<dyn Clock>) -> UnderWay {
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let store = store_with(data, &settings(&data.join("files"), ""));
    let jobs = Box::new(spawner.clone());
    let indexer = Indexer::new(
        (cache(data), Arc::new(DiskScanner)),
        jobs,
        Box::new(watcher.clone()),
        clock,
        NAMES_BUDGET,
    );
    let mut controller = Controller::new(store, indexer);
    spawner.run_all();
    let root = data.join("files");
    watcher.feed().changed(&root);
    let _first = controller.poll(seconds(1));
    assert_eq!(controller.poll(seconds(2)), BUSY, "the update runs");
    UnderWay { controller, root, spawner, watcher }
}

fn watching<S>(data: &Path, spawner: S, watcher: &FakeWatcher, clock: &FakeClock) -> Controller
where
    S: Spawner + 'static,
{
    let store = store_with(data, &settings(&data.join("files"), ""));
    Controller::new(store, timed(data, spawner, watcher, clock, NAMES_BUDGET))
}

#[test]
fn live_updates_are_spaced_by_twice_what_they_took() {
    let data = tree(&["files/a.txt"]);
    let mut update = under_way(data.path(), Arc::new(Ticking::default()));
    update.spawner.run_all();
    let _applied = update.controller.poll(seconds(5));
    update.watcher.feed().changed(&update.root);
    let next = update.controller.poll(seconds(5));
    assert_eq!(next, Some(seconds(6)), "3 s spent, then 6 s apart");
}

#[test]
fn a_live_update_is_paced_by_its_own_duration_not_by_when_its_result_was_seen() {
    let data = tree(&["files/a.txt"]);
    let clock = FakeClock::default();
    let mut update = under_way(data.path(), Arc::new(clock.clone()));
    clock.set(seconds(2));
    update.spawner.run_all();
    let _late = update.controller.poll(seconds(60));
    update.watcher.feed().changed(&update.root);
    let next = update.controller.poll(seconds(60));
    assert_eq!(next, Some(seconds(1)), "the update took no time");
}

#[test]
fn a_rescan_clicked_during_a_live_update_does_not_count_as_its_cost() {
    let data = tree(&["files/a.txt"]);
    let mut update = under_way(data.path(), Arc::new(FakeClock::default()));
    update.controller.rescan();
    update.spawner.run_all();
    let _scanned = update.controller.poll(seconds(183));
    update.watcher.feed().changed(&update.root);
    let next = update.controller.poll(seconds(183));
    assert_eq!(next, Some(seconds(1)), "only the quiet second");
}

#[test]
fn a_live_update_that_stops_unexpectedly_is_followed_by_a_full_rescan() {
    let data = tree(&["files/a.txt"]);
    let (spawner, watcher) = (Switched::new(Mode::Hold), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher, &FakeClock::default());
    spawner.held.run_all();
    let _scanned = controller.poll(seconds(1));
    watcher.feed().changed(&data.path().join("files"));
    let _first = controller.poll(seconds(2));
    spawner.switch(Mode::Drop);
    assert_eq!(controller.poll(seconds(3)), BUSY, "the update is dropped unrun");
    spawner.switch(Mode::Hold);
    assert_eq!(controller.poll(seconds(4)), BUSY);
    assert_eq!(notes(&controller), ["the scan stopped unexpectedly; click Rescan to try again"]);
    assert_eq!(controller.indexer().scanned(), Some(0), "a full rescan runs");
}

#[test]
fn an_update_that_cannot_start_is_reported_and_a_rescan_retried_until_one_starts() {
    let data = tree(&["files/a.txt"]);
    let (spawner, watcher) = (Switched::new(Mode::Hold), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher, &FakeClock::default());
    spawner.held.run_all();
    let _scanned = controller.poll(seconds(1));
    fs::remove_file(data.path().join("files").join("a.txt")).expect("removed");
    watcher.feed().changed(&data.path().join("files"));
    let _first = controller.poll(seconds(2));
    spawner.switch(Mode::Fail);
    assert_eq!(controller.poll(seconds(3)), BUSY, "checks again shortly");
    assert_eq!(notes(&controller), [NO_THREADS]);
    assert_eq!(controller.poll(seconds(4)), Some(seconds(1)), "a rescan follows the lost update");
    assert_eq!(controller.poll(seconds(5)), BUSY, "which cannot start either");
    assert_eq!(controller.poll(seconds(6)), Some(seconds(1)), "and is tried again");
    spawner.switch(Mode::Hold);
    assert_eq!(controller.poll(seconds(7)), BUSY);
    spawner.held.run_all();
    let _rescanned = controller.poll(seconds(8));
    assert!(!names(&controller).contains(&"a.txt".to_owned()), "the deleted file is gone");
    assert_eq!(notes(&controller), Vec::<&str>::new());
}
