// The size map while it is measured: its spinner, and when searches and live changes are measured.

use alloc::sync::Arc;
use core::time::Duration;
use std::path::Path;

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::map::{MEASURING, drive, map_shown, settle_steps, sized, tile};
use super::{
    EverythingApp, FRAME, Platform, Start, app_with, elapse, indexer, inline, removals, visible,
};
use crate::app::clock::Clock as _;
use crate::app::indexer::Indexer;
use crate::app::jobs::Spawner;
use crate::app::measure::Measurer;
use crate::system::tray::Tray;
use crate::system::wake::Wake;
use crate::test_support::{
    FailingSpawner, FakeAutostart, FakeClock, FakeSummons, FakeWatcher, HeldSpawner, InlineSpawner,
    RecordingDesktop,
};

const TWO_SECONDS: usize = 120;

// The platform of a window whose map is measured by the jobs the spawner runs.
fn measuring_platform(clock: &FakeClock, spawner: Box<dyn Spawner>) -> Platform {
    Platform {
        autostart: Box::new(FakeAutostart::default()),
        clock: Arc::new(clock.clone()),
        desktop: Box::new(RecordingDesktop::default()),
        measurer: Measurer::new(spawner, Wake::new(|| {})),
        removals: removals(),
        summons: Box::new(FakeSummons::default()),
        tray: None::<Box<dyn Tray>>,
    }
}

// A window showing the map, with the indexer given, that measures with the spawner given.
fn held_with(
    dir: &Path,
    indexer: Indexer,
    clock: &FakeClock,
    spawner: Box<dyn Spawner>,
) -> Harness<'static, EverythingApp> {
    map_shown(dir, |_| {});
    let app = app_with(dir, indexer, Start::Normal, measuring_platform(clock, spawner));
    let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
    settle_steps(&mut harness);
    harness
}

fn held_map(dir: &Path, clock: &FakeClock, held: &HeldSpawner) -> Harness<'static, EverythingApp> {
    held_with(dir, inline(dir, clock), clock, Box::new(held.clone()))
}

// The drive with its map measured once, and the clock and held jobs of its window.
fn measured(
    watcher: &FakeWatcher,
) -> (tempfile::TempDir, Harness<'static, EverythingApp>, FakeClock, HeldSpawner) {
    let dir = drive();
    let (clock, held) = (FakeClock::default(), HeldSpawner::default());
    let live = indexer(dir.path(), Box::new(InlineSpawner), watcher, &clock);
    let mut harness = held_with(dir.path(), live, &clock, Box::new(held.clone()));
    held.run_all();
    settle_steps(&mut harness);
    (dir, harness, clock, held)
}

#[test]
fn the_map_says_it_is_measuring_until_the_footprint_comes() {
    let dir = drive();
    let clock = FakeClock::default();
    let held = HeldSpawner::default();
    let mut harness = held_map(dir.path(), &clock, &held);
    assert!(harness.query_by_label(MEASURING).is_some());
    assert!(!tile(&harness, "big, 70.0 KB"));
    held.run_all();
    settle_steps(&mut harness);
    assert!(harness.query_by_label(MEASURING).is_none());
    assert!(tile(&harness, "big, 70.0 KB"));
}

#[test]
fn while_a_new_search_is_measured_the_map_is_cleared_and_says_so() {
    let (_dir, mut harness, _clock, held) = measured(&FakeWatcher::default());
    assert!(tile(&harness, "big, 70.0 KB") && harness.query_by_label(MEASURING).is_none());
    // The map's spinner turns until the footprint comes, so the window is stepped, not settled.
    harness.get_by_role(Role::TextInput).type_text("d.txt");
    settle_steps(&mut harness);
    assert!(!tile(&harness, "big, 70.0 KB"), "the last map no longer stands for the list");
    assert!(harness.query_by_label(MEASURING).is_some());
    held.run_all();
    settle_steps(&mut harness);
    assert!(tile(&harness, "d.txt, 4.00 KB") && !tile(&harness, "big, 70.0 KB"));
}

#[test]
fn live_updates_keep_the_map_and_measure_it_again_after_a_pause() {
    let watcher = FakeWatcher::default();
    let (dir, mut harness, clock, held) = measured(&watcher);
    assert!(tile(&harness, "small, 4.00 KB"));
    let small = dir.path().join("data").join("small");
    sized(&small, &[("new.bin", 50 * 1024)]);
    watcher.feed().changed(&small);
    elapse(&mut harness, &clock, TWO_SECONDS, FRAME);
    assert!(visible(&harness, "new.bin"), "the list has the change");
    assert!(harness.query_by_label(MEASURING).is_none(), "a live change measures quietly");
    assert!(tile(&harness, "small, 4.00 KB"), "the last map stays meanwhile");
    assert_eq!(format!("{held:?}"), "HeldSpawner(0 jobs)", "and waits for the pause");
    elapse(&mut harness, &clock, TWO_SECONDS, FRAME);
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)");
    held.run_all();
    settle_steps(&mut harness);
    assert!(tile(&harness, "small, 54.0 KB"));
}

#[test]
fn a_full_scan_shows_on_the_map_at_once() {
    let (dir, mut harness, _clock, held) = measured(&FakeWatcher::default());
    assert!(tile(&harness, "small, 4.00 KB"));
    sized(&dir.path().join("data").join("small"), &[("new.bin", 50 * 1024)]);
    harness.get_by_role_and_label(Role::Status, "Live").click();
    settle_steps(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Rescan now").click();
    settle_steps(&mut harness);
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)", "no pause, as for a live change");
    held.run_all();
    settle_steps(&mut harness);
    assert!(tile(&harness, "small, 54.0 KB"));
}

// What a live change of the small folder shows on the map, once the list holds it.
fn changed_live(
    harness: &mut Harness<'_, EverythingApp>,
    clock: &FakeClock,
    dir: &Path,
    watcher: &FakeWatcher,
) {
    let small = dir.join("data").join("small");
    sized(&small, &[("new.bin", 50 * 1024)]);
    watcher.feed().changed(&small);
    for _frame in 0..TWO_SECONDS {
        if visible(harness, "new.bin") {
            break;
        }
        elapse(harness, clock, 1, FRAME);
    }
    assert!(visible(harness, "new.bin"), "the list has the change");
}

#[test]
fn a_live_change_is_measured_as_the_pause_since_the_last_measuring_ends() {
    let watcher = FakeWatcher::default();
    let (dir, mut harness, clock, held) = measured(&watcher);
    let asked = clock.now();
    changed_live(&mut harness, &clock, dir.path(), &watcher);
    assert_eq!(format!("{held:?}"), "HeldSpawner(0 jobs)", "within the pause");
    clock.set(asked.saturating_add(Duration::from_secs(3)));
    harness.step();
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)", "the frame the pause ends");
}

#[test]
fn a_live_change_after_a_quiet_spell_is_measured_at_once() {
    let watcher = FakeWatcher::default();
    let (dir, mut harness, clock, held) = measured(&watcher);
    elapse(&mut harness, &clock, TWO_SECONDS.saturating_mul(2), FRAME);
    assert_eq!(format!("{held:?}"), "HeldSpawner(0 jobs)", "nothing changed meanwhile");
    changed_live(&mut harness, &clock, dir.path(), &watcher);
    elapse(&mut harness, &clock, 2, FRAME);
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)", "the last measuring is long past");
}

#[test]
fn a_map_that_cannot_be_measured_says_so_and_draws_nothing() {
    let dir = drive();
    let clock = FakeClock::default();
    let harness =
        held_with(dir.path(), inline(dir.path(), &clock), &clock, Box::new(FailingSpawner));
    let refused = "could not measure the listed rows: no threads left";
    assert!(harness.query_by_label(refused).is_some(), "told in the panel");
    assert!(!tile(&harness, "big, 70.0 KB") && harness.query_by_label(MEASURING).is_none());
}
