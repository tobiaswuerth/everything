use core::time::Duration;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};

use super::{Controller, FailsAfterFirst, cache, names, settings, store_with, watched};
use crate::app::indexer::Indexer;
use crate::app::jobs::{Spawner, ThreadSpawner};
use crate::domain::index::MAX_NAME_BYTES;
use crate::domain::settings::{SettingsDraft, Theme};
use crate::system::wake::Wake;
use crate::system::watch::NotifyWatcher;
use crate::test_support::{FakeWatcher, HeldSpawner, InlineSpawner, Locked, tree, write_file};

const BUSY: Option<Duration> = Some(Duration::from_millis(100));

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn watching<S>(data: &Path, spawner: S, watcher: &FakeWatcher) -> Controller
where
    S: Spawner + 'static,
{
    let store = store_with(data, &settings(&data.join("files"), ""));
    Controller::new(store, watched(data, spawner, watcher, MAX_NAME_BYTES))
}

#[test]
fn a_change_is_listed_a_quiet_second_later_without_a_full_scan() {
    let data = tree(&["files/docs/a.txt"]);
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher);
    assert_eq!(watcher.watched(), [vec![data.path().join("files")]]);
    spawner.run_all();
    assert_eq!(controller.poll(seconds(1)), None, "idle: no periodic rescans while watched");
    let docs = data.path().join("files").join("docs");
    write_file(&docs.join("b.txt"), b"");
    watcher.feed().changed(&docs);
    assert_eq!(controller.poll(seconds(5)), Some(seconds(1)), "waits for quiet");
    assert_eq!(controller.poll(seconds(6)), BUSY);
    assert_eq!(controller.indexer().scanned(), None, "no full scan");
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)");
    spawner.run_all();
    let _wait = controller.poll(seconds(7));
    assert!(names(&controller).contains(&"b.txt".to_owned()));
    assert_eq!(controller.message(), None);
}

#[test]
fn changes_made_while_a_full_scan_runs_are_applied_after_it() {
    let data = tree(&["files/a.txt"]);
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher);
    spawner.run_all();
    let root = data.path().join("files");
    write_file(&root.join("late.txt"), b"");
    watcher.feed().changed(&root);
    assert_eq!(controller.poll(seconds(1)), Some(seconds(1)));
    assert!(!names(&controller).contains(&"late.txt".to_owned()), "the scan missed it");
    assert_eq!(controller.poll(seconds(2)), BUSY);
    spawner.run_all();
    let _wait = controller.poll(seconds(3));
    assert!(names(&controller).contains(&"late.txt".to_owned()));
}

#[test]
fn an_overflowing_watcher_triggers_a_full_rescan() {
    let data = tree(&["files/a.txt"]);
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher);
    spawner.run_all();
    let _wait = controller.poll(seconds(1));
    watcher.feed().overflow();
    assert_eq!(controller.poll(seconds(2)), BUSY);
    assert_eq!(controller.indexer().scanned(), Some(0), "a full scan");
    assert_eq!(watcher.watched().len(), 2, "watching again from scratch");
}

#[test]
fn roots_that_cannot_be_watched_are_reported_and_periodic_rescans_stay_on() {
    let data = tree(&["files/a.txt"]);
    let problem = "live updates are off for files: access denied";
    let watcher = FakeWatcher::with_problem(problem);
    let mut controller = watching(data.path(), InlineSpawner, &watcher);
    assert_eq!(controller.poll(seconds(1)), Some(Duration::from_mins(10)));
    assert_eq!(controller.message(), Some(problem));
}

#[test]
fn a_folder_that_cannot_be_read_in_a_live_update_is_reported_as_unreadable() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let watcher = FakeWatcher::default();
    let mut controller = watching(data.path(), InlineSpawner, &watcher);
    let _wait = controller.poll(seconds(1));
    let locked = root.join("locked");
    write_file(&locked.join("secret.txt"), b"s");
    let lock = Locked::new(&locked);
    watcher.feed().changed(&root);
    let _first = controller.poll(seconds(2));
    let _relisted = controller.poll(seconds(3));
    let _applied = controller.poll(seconds(4));
    drop(lock);
    assert_eq!(controller.unreadable(), [locked.display().to_string()]);
    assert!(names(&controller).contains(&"locked".to_owned()));
    assert!(!names(&controller).contains(&"secret.txt".to_owned()));
}

#[test]
fn a_live_update_that_fails_is_followed_by_a_full_rescan() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let limit = u32::try_from(root.display().to_string().len() + 8).expect("short");
    let mut controller =
        Controller::new(store, watched(data.path(), spawner.clone(), &watcher, limit));
    spawner.run_all();
    let _scanned = controller.poll(seconds(1));
    write_file(&root.join("a-name-too-long-to-fit.txt"), b"");
    watcher.feed().changed(&root);
    let _first = controller.poll(seconds(2));
    let _relisting = controller.poll(seconds(3));
    spawner.run_all();
    assert_eq!(controller.indexer().scanned(), None);
    let _failed = controller.poll(seconds(4));
    assert!(controller.message().unwrap_or_default().starts_with("the live update failed"));
    assert_eq!(controller.indexer().scanned(), Some(0), "a full rescan runs");
}

#[test]
fn an_update_that_no_longer_fits_the_index_is_reported() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let watcher = FakeWatcher::default();
    let limit = u32::try_from(root.display().to_string().len() + 8).expect("short");
    let mut controller =
        Controller::new(store, watched(data.path(), InlineSpawner, &watcher, limit));
    let _wait = controller.poll(seconds(1));
    write_file(&root.join("a-name-too-long-to-fit.txt"), b"");
    watcher.feed().changed(&root);
    let _first = controller.poll(seconds(2));
    let _relisted = controller.poll(seconds(3));
    let _applied = controller.poll(seconds(4));
    let message = controller.message().unwrap_or_default();
    assert!(message.starts_with("the live update failed: the index is full"), "{message}");
    assert_eq!(names(&controller).len(), 2, "the last good index stays");
}

#[test]
fn an_update_that_cannot_start_is_reported() {
    let data = tree(&["files/a.txt"]);
    let held = HeldSpawner::default();
    let watcher = FakeWatcher::default();
    let mut controller = watching(data.path(), FailsAfterFirst::new(&held), &watcher);
    held.run_all();
    let _wait = controller.poll(seconds(1));
    fs::remove_file(data.path().join("files").join("a.txt")).expect("removed");
    watcher.feed().changed(&data.path().join("files"));
    let _first = controller.poll(seconds(2));
    assert_eq!(controller.poll(seconds(3)), BUSY, "checks again shortly");
    assert_eq!(controller.message(), Some("could not start the scan: no threads left"));
    assert_eq!(controller.poll(seconds(4)), None);
}

#[test]
fn a_live_update_does_not_postpone_the_periodic_rescan() {
    let data = tree(&["files/a.txt"]);
    let watcher = FakeWatcher::with_problem("live updates are off for one root: denied");
    let mut controller = watching(data.path(), InlineSpawner, &watcher);
    assert_eq!(controller.poll(seconds(1)), Some(seconds(600)));
    watcher.feed().changed(&data.path().join("files"));
    assert_eq!(controller.poll(seconds(100)), Some(seconds(1)));
    assert_eq!(controller.poll(seconds(101)), BUSY);
    assert_eq!(controller.poll(seconds(102)), Some(seconds(499)), "still due 600 s after the scan");
}

#[test]
fn a_rescan_started_during_a_live_update_discards_the_update_quietly() {
    let data = tree(&["files/a.txt"]);
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher);
    spawner.run_all();
    let root = data.path().join("files");
    write_file(&root.join("b.txt"), b"");
    watcher.feed().changed(&root);
    let _first = controller.poll(seconds(1));
    assert_eq!(controller.poll(seconds(2)), BUSY, "the update is running");
    controller.rescan();
    spawner.run(0);
    let _cancelled = controller.poll(seconds(3));
    assert_eq!(controller.message(), None, "a cancelled update is no failure");
    spawner.run_all();
    let _scanned = controller.poll(seconds(4));
    assert!(names(&controller).contains(&"b.txt".to_owned()));
}

#[test]
fn a_rescan_by_hand_that_cannot_start_is_reported() {
    let data = tree(&["files/a.txt"]);
    let held = HeldSpawner::default();
    let mut controller =
        watching(data.path(), FailsAfterFirst::new(&held), &FakeWatcher::default());
    controller.rescan();
    assert_eq!(controller.message(), Some("could not start the scan: no threads left"));
}

#[test]
fn settings_that_turn_invalid_stop_live_updates() {
    let data = tree(&["files/a.txt"]);
    let (spawner, watcher) = (HeldSpawner::default(), FakeWatcher::default());
    let mut controller = watching(data.path(), spawner.clone(), &watcher);
    spawner.run_all();
    let _idle = controller.poll(seconds(1));
    let path = data.path().join("appdata").join("settings.toml");
    write_file(&path, b"exclude_names = [\"[\"]\n");
    let mut draft = SettingsDraft::new(controller.settings());
    *draft.theme_mut() = Theme::Dark;
    assert!(controller.apply_settings(draft.parse().expect("valid")).is_err(), "changed meanwhile");
    let message = controller.message().unwrap_or_default();
    assert!(message.starts_with("invalid pattern"), "{message}");
    watcher.feed().changed(&data.path().join("files"));
    assert_eq!(controller.poll(seconds(5)), Some(seconds(596)), "only the periodic rescan");
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(0 jobs)");
}

fn polled_until<F>(
    controller: &mut Controller,
    now: &mut Duration,
    woken: &Receiver<()>,
    done: F,
) -> bool
where
    F: Fn(&Controller) -> bool,
{
    (0..1_000_u16).any(|_| {
        let _wait = controller.poll(*now);
        *now = now.saturating_add(Duration::from_millis(100));
        let _woken = woken.recv_timeout(Duration::from_millis(10));
        done(controller)
    })
}

fn really_watched(data: &Path) -> (Controller, Receiver<()>) {
    let store = store_with(data, &settings(&data.join("files"), ""));
    let (signal, woken) = mpsc::channel();
    let wake = Wake::new(move || {
        let _: Option<()> = signal.send(()).ok();
    });
    let watcher = Box::new(NotifyWatcher::new(wake));
    let indexer = Indexer::new(
        cache(data),
        Box::new(ThreadSpawner::new().expect("threads")),
        watcher,
        MAX_NAME_BYTES,
    );
    (Controller::new(store, indexer), woken)
}

fn paths(controller: &Controller) -> Vec<String> {
    let results = controller.results();
    results.rows().iter().map(|&id| results.snapshot().path(id)).collect()
}

#[test]
fn the_real_watcher_and_worker_threads_list_a_new_file() {
    let data = tree(&["files/docs/a.txt"]);
    let (mut controller, woken) = really_watched(data.path());
    let mut now = Duration::ZERO;
    let listed =
        |name: &'static str| move |shown: &Controller| names(shown).contains(&name.to_owned());
    assert!(polled_until(&mut controller, &mut now, &woken, listed("a.txt")), "scanned");
    write_file(&data.path().join("files").join("docs").join("b.txt"), b"");
    assert!(polled_until(&mut controller, &mut now, &woken, listed("b.txt")), "updated live");
    assert_eq!(controller.message(), None);
}

#[test]
fn a_folder_renamed_away_and_made_again_is_listed_as_it_is_on_disk() {
    let data = tree(&["files/docs/a.txt"]);
    let (mut controller, woken) = really_watched(data.path());
    let mut now = Duration::ZERO;
    let root = data.path().join("files");
    let (stale, moved) = (root.join("docs").join("a.txt"), root.join("old").join("a.txt"));
    let listed = |path: &Path| {
        let text = path.display().to_string();
        move |shown: &Controller| paths(shown).contains(&text)
    };
    assert!(polled_until(&mut controller, &mut now, &woken, listed(&stale)), "scanned");
    fs::rename(root.join("docs"), root.join("old")).expect("renamed away");
    fs::create_dir_all(root.join("docs")).expect("made again");
    assert!(polled_until(&mut controller, &mut now, &woken, listed(&moved)), "updated live");
    assert!(!listed(&stale)(&controller), "the folder made again is empty");
    assert!(listed(&root.join("docs"))(&controller));
}
