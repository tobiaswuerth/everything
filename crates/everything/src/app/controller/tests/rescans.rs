use core::time::Duration;
use std::path::Path;

use core::cell::Cell;
use std::io;

use super::{Controller, cache, names, settings, store_with};
use crate::app::indexer::{Job, Spawner};
use crate::domain::index::MAX_NAME_BYTES;
use crate::domain::settings::SettingsDraft;
use crate::test_support::{HeldSpawner, tree, write_file};

const BUSY: Option<Duration> = Some(Duration::from_millis(100));

#[derive(Debug)]
struct FailsAfterFirst {
    held: HeldSpawner,
    started: Cell<u8>,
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

fn finished_once(data: &Path, spawner: &HeldSpawner, at: Duration) -> Controller {
    let store = store_with(data, &settings(&data.join("files"), ""));
    let mut controller =
        Controller::new(store, cache(data), Box::new(spawner.clone()), MAX_NAME_BYTES);
    assert_eq!(controller.poll(Duration::ZERO), BUSY, "polled often while it scans");
    spawner.run_all();
    let _wait = controller.poll(at);
    controller
}

fn jobs(spawner: &HeldSpawner) -> String {
    format!("{spawner:?}")
}

fn later(start: Duration, by: Duration) -> Duration {
    start.saturating_add(by)
}

#[test]
fn a_periodic_rescan_starts_its_interval_after_the_last_scan_finished() {
    let data = tree(&["files/old.txt"]);
    let spawner = HeldSpawner::default();
    let finished = Duration::from_secs(30);
    let mut controller = finished_once(data.path(), &spawner, finished);
    assert_eq!(controller.poll(finished), Some(Duration::from_mins(10)), "wakes when it is due");
    write_file(&data.path().join("files").join("new.txt"), b"");
    let almost = later(finished, Duration::from_secs(599));
    assert_eq!(controller.poll(almost), Some(Duration::from_secs(1)));
    assert_eq!(jobs(&spawner), "HeldSpawner(0 jobs)");
    let due = later(finished, Duration::from_mins(10));
    assert_eq!(controller.poll(due), BUSY);
    assert_eq!(jobs(&spawner), "HeldSpawner(1 jobs)", "a scan, without loading");
    assert_eq!(controller.poll(later(due, Duration::from_hours(1))), BUSY, "never while scanning");
    assert_eq!(jobs(&spawner), "HeldSpawner(1 jobs)", "the running scan is left alone");
    spawner.run_all();
    let next = later(due, Duration::from_secs(5));
    assert_eq!(controller.poll(next), Some(Duration::from_mins(10)));
    assert!(names(&controller).contains(&"new.txt".to_owned()));
}

#[test]
fn a_changed_interval_or_turning_rescans_off_applies_at_once() {
    let data = tree(&["files/a.txt"]);
    let spawner = HeldSpawner::default();
    let mut controller = finished_once(data.path(), &spawner, Duration::ZERO);
    let mut draft = SettingsDraft::new(controller.settings());
    *draft.rescan_minutes_mut() = 1;
    controller.apply_settings(draft.parse().expect("valid")).expect("applies");
    assert_eq!(jobs(&spawner), "HeldSpawner(0 jobs)", "when to rescan is no reason to scan");
    assert_eq!(controller.poll(Duration::from_secs(45)), Some(Duration::from_secs(15)));
    *draft.rescan_mut() = false;
    controller.apply_settings(draft.parse().expect("valid")).expect("applies");
    assert_eq!(controller.poll(Duration::from_hours(48)), None, "no wake-ups when it is off");
    assert_eq!(jobs(&spawner), "HeldSpawner(0 jobs)");
}

#[test]
fn rescanning_by_hand_scans_again_without_loading_the_saved_index() {
    let data = tree(&["files/a.txt"]);
    let spawner = HeldSpawner::default();
    let mut controller = finished_once(data.path(), &spawner, Duration::ZERO);
    write_file(&data.path().join("files").join("b.txt"), b"");
    controller.rescan();
    assert_eq!(jobs(&spawner), "HeldSpawner(1 jobs)");
    assert_eq!(controller.indexer().scanned(), Some(0));
    spawner.run_all();
    assert_eq!(controller.poll(Duration::from_secs(7)), Some(Duration::from_mins(10)));
    assert!(names(&controller).contains(&"b.txt".to_owned()));
}

#[test]
fn a_periodic_rescan_that_cannot_start_is_reported_and_tried_again_an_interval_later() {
    let data = tree(&["files/a.txt"]);
    let held = HeldSpawner::default();
    let spawner = FailsAfterFirst { held: held.clone(), started: Cell::new(0) };
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let mut controller =
        Controller::new(store, cache(data.path()), Box::new(spawner), MAX_NAME_BYTES);
    held.run_all();
    let _wait = controller.poll(Duration::ZERO);
    assert_eq!(controller.poll(Duration::from_mins(10)), BUSY);
    assert_eq!(controller.message(), Some("could not start the scan: no threads left"));
    let soon = Duration::from_secs(601);
    assert_eq!(controller.poll(soon), Some(Duration::from_secs(599)), "not retried every frame");
}
