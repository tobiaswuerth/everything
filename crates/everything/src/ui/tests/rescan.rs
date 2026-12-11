use core::time::Duration;

use eframe::egui::ViewportId;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{
    EverythingApp, elapse, fixture, open_watched, open_with, prepare, settle, store, visible,
};
use crate::domain::settings::{Settings, SettingsDraft};
use crate::test_support::{FakeClock, FakeWatcher, HeldSpawner, InlineSpawner, write_file};

const FIFTY_SECONDS: usize = 200;
const FIFTEEN_SECONDS: usize = 60;
const QUARTER_SECOND: f32 = 0.25;

fn rescan_disabled(harness: &Harness<'_, EverythingApp>) -> bool {
    harness.get_by_role_and_label(Role::Button, "Rescan").accesskit_node().is_disabled()
}

fn status(harness: &Harness<'_, EverythingApp>, label: &str) -> bool {
    harness.query_by_role_and_label(Role::Status, label).is_some()
}

fn rescan_shown(harness: &Harness<'_, EverythingApp>) -> bool {
    harness.query_by_role_and_label(Role::Button, "Rescan").is_some()
}

#[test]
fn with_live_updates_the_bar_says_live_and_rescans_from_its_menu() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let spawner = HeldSpawner::default();
    let mut harness = open_with(dir.path(), Box::new(spawner.clone()));
    assert!(status(&harness, "Indexing\u{2026}"), "while the first scan runs");
    assert!(!rescan_shown(&harness));
    spawner.run_all();
    settle(&mut harness);
    assert!(status(&harness, "Live"));
    assert!(!rescan_shown(&harness), "live updates make the button redundant");
    for (file, secondary) in [("added.txt", true), ("also.txt", false)] {
        write_file(&dir.path().join("data").join(file), b"");
        let live = harness.get_by_role_and_label(Role::Status, "Live");
        if secondary {
            live.click_secondary();
        } else {
            live.click();
        }
        settle(&mut harness);
        harness.get_by_role_and_label(Role::Button, "Rescan now").click();
        settle(&mut harness);
        assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)", "secondary click: {secondary}");
        assert!(status(&harness, "Indexing\u{2026}"));
        spawner.run_all();
        settle(&mut harness);
        assert!(visible(&harness, file));
    }
    assert!(visible(&harness, "8 objects"));
}

#[test]
fn where_live_updates_miss_a_folder_the_rescan_button_stays_and_waits_while_a_scan_runs() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let spawner = HeldSpawner::default();
    let watcher = FakeWatcher::with_problem("live updates cannot follow D:\\data: access denied");
    let clock = FakeClock::default();
    let mut harness =
        open_watched(dir.path(), Box::new(spawner.clone()), &watcher, &clock, QUARTER_SECOND);
    assert!(rescan_disabled(&harness), "disabled while the first scan runs");
    spawner.run_all();
    settle(&mut harness);
    assert!(!rescan_disabled(&harness));
    assert!(!status(&harness, "Live"));
    write_file(&dir.path().join("data").join("added.txt"), b"");
    harness.get_by_role_and_label(Role::Button, "Rescan").click();
    settle(&mut harness);
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)");
    assert!(rescan_disabled(&harness));
    spawner.run_all();
    settle(&mut harness);
    assert!(visible(&harness, "added.txt"));
    assert!(harness.query_by_label_contains("7 objects").is_some(), "beside the problem");
}

#[test]
fn without_live_updates_rescans_follow_the_interval_from_settings() {
    let dir = fixture();
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = dir.path().join("data").display().to_string();
    *draft.rescan_minutes_mut() = 1;
    store(dir.path()).save(&Settings::default(), &draft.parse().expect("valid")).expect("saves");
    let spawner = HeldSpawner::default();
    let refusing = FakeWatcher::refusing("live updates are off: not supported here");
    let clock = FakeClock::default();
    let mut harness =
        open_watched(dir.path(), Box::new(spawner.clone()), &refusing, &clock, QUARTER_SECOND);
    spawner.run_all();
    settle(&mut harness);
    harness.input_mut().focused = false;
    settle(&mut harness);
    let wake =
        harness.output().viewport_output.get(&ViewportId::ROOT).map(|root| root.repaint_delay);
    assert!(wake.is_some_and(|delay| delay <= Duration::from_mins(1)), "{wake:?}");
    elapse(&mut harness, &clock, FIFTY_SECONDS, QUARTER_SECOND);
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(0 jobs)");
    elapse(&mut harness, &clock, FIFTEEN_SECONDS, QUARTER_SECOND);
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)", "a minute after the last scan");
}

fn rescan_row(watcher: &FakeWatcher) -> (Harness<'static, EverythingApp>, tempfile::TempDir) {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let clock = FakeClock::default();
    let mut harness =
        open_watched(dir.path(), Box::new(InlineSpawner), watcher, &clock, QUARTER_SECOND);
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    (harness, dir)
}

fn row_enabled(harness: &Harness<'_, EverythingApp>) -> [bool; 2] {
    [(Role::CheckBox, "every"), (Role::SpinButton, "Rescan")].map(|(role, label)| {
        !harness.get_by_role_and_label(role, label).accesskit_node().is_disabled()
    })
}

#[test]
fn with_live_updates_on_every_folder_the_rescan_setting_is_off_and_says_why() {
    let (harness, _dir) = rescan_row(&FakeWatcher::default());
    assert_eq!(row_enabled(&harness), [false, false]);
    assert!(
        harness.query_by_label_contains("not needed: live updates follow every folder").is_some()
    );
    assert!(harness.query_by_label_contains("where live updates are unavailable").is_none());
}

#[test]
fn where_live_updates_miss_a_folder_or_cannot_start_rescans_can_be_set() {
    let missing = FakeWatcher::with_problem("live updates cannot follow D:\\data: access denied");
    let refusing = FakeWatcher::refusing("live updates are off: not supported here");
    for watcher in [missing, refusing] {
        let (harness, _dir) = rescan_row(&watcher);
        assert_eq!(row_enabled(&harness), [true, true], "{watcher:?}");
        assert!(harness.query_by_label_contains("where live updates are unavailable").is_some());
        assert!(harness.query_by_label_contains("not needed").is_none(), "{watcher:?}");
    }
}

// Live updates make the setting moot, so it can be changed only where they are unavailable.
#[test]
fn turning_rescans_off_in_settings_is_saved() {
    let (mut harness, dir) =
        rescan_row(&FakeWatcher::refusing("live updates are off: not supported here"));
    harness.get_by_role_and_label(Role::CheckBox, "every").click();
    settle(&mut harness);
    let minutes = harness.get_by_role_and_label(Role::SpinButton, "Rescan");
    assert!(minutes.accesskit_node().is_disabled(), "the minutes only matter when it is on");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert_eq!(store(dir.path()).load().expect("loads").rescan_interval(), None);
}
