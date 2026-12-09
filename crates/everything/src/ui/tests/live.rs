use std::path::Path;

use eframe::egui::Modifiers;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::rows::{chosen, menu};
use super::{EverythingApp, FRAME, fixture, open_watched, prepare, settle, visible};
use crate::test_support::{FakeWatcher, InlineSpawner, write_file};

const TWO_SECONDS: usize = 120;

fn watched(dir: &Path, watcher: &FakeWatcher) -> Harness<'static, EverythingApp> {
    prepare(dir, &[&dir.join("data")]);
    open_watched(dir, Box::new(InlineSpawner), watcher, FRAME)
}

fn created(dir: &Path, watcher: &FakeWatcher, relative: &str) {
    let path = dir.join("data").join(relative);
    write_file(&path, b"");
    watcher.feed().changed(path.parent().expect("in a folder"));
}

#[test]
fn a_file_created_on_disk_is_listed_moments_later() {
    let dir = fixture();
    let watcher = FakeWatcher::default();
    let mut harness = watched(dir.path(), &watcher);
    created(dir.path(), &watcher, "docs\\fresh.txt");
    harness.run_steps(TWO_SECONDS);
    assert!(visible(&harness, "fresh.txt"));
    assert!(visible(&harness, "7 objects"));
}

#[test]
fn the_list_holds_still_while_a_row_menu_is_open() {
    let dir = fixture();
    let watcher = FakeWatcher::default();
    let mut harness = watched(dir.path(), &watcher);
    harness.get_by_label("song.mp3").click_secondary();
    settle(&mut harness);
    created(dir.path(), &watcher, "docs\\a-first.txt");
    harness.run_steps(TWO_SECONDS);
    assert!(!visible(&harness, "a-first.txt"), "not while the menu is open");
    assert_eq!(chosen(&mut harness, "Copy name"), Some("song.mp3".to_owned()));
    harness.run_steps(TWO_SECONDS);
    assert!(visible(&harness, "a-first.txt"), "applied once it closed");
}

#[test]
fn the_selection_stays_on_its_files_when_the_list_changes() {
    let dir = fixture();
    let watcher = FakeWatcher::default();
    let mut harness = watched(dir.path(), &watcher);
    harness.get_by_label("song.mp3").click();
    settle(&mut harness);
    created(dir.path(), &watcher, "docs\\a-first.txt");
    harness.run_steps(TWO_SECONDS);
    assert!(visible(&harness, "a-first.txt"));
    harness.get_by_label("Report.txt").click_modifiers(Modifiers::COMMAND);
    settle(&mut harness);
    assert_eq!(
        menu(&mut harness, "song.mp3", "Copy name"),
        Some("Report.txt\r\nsong.mp3".to_owned())
    );
}
