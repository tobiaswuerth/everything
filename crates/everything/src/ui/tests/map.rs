use alloc::sync::Arc;
use std::fs::{self, File};
use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{
    EverythingApp, FRAME, Platform, Start, app_with, inline, layouts, open, prepare, removals,
    settle, type_into_search, visible,
};
use crate::app::measure::Measurer;
use crate::domain::footprint::Measure;
use crate::domain::layout::{Layout, MapChange};
use crate::system::tray::Tray;
use crate::test_support::{FakeClock, FakeSummons, HeldSpawner, RecordingDesktop};

const MEASURING: &str = "Measuring\u{2026}";
const NO_SPACE: &str = "The listed entries take up no space; Count shows how many there are.";
const TOGGLE: &str = "Size map";

pub(super) fn sized(root: &Path, files: &[(&str, u64)]) {
    for &(name, bytes) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().expect("in a folder")).expect("folder made");
        File::create(&path).expect("file made").set_len(bytes).expect("sized");
    }
}

// data: big 70 KB (a.bin 40, b.bin 20, inner/c.bin 10), small 4 KB (d.txt), tiny 100 B (e.txt).
pub(super) fn drive() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temporary folder");
    let data = dir.path().join("data");
    sized(
        &data,
        &[
            ("big/a.bin", 40 * 1024),
            ("big/b.bin", 20 * 1024),
            ("big/inner/c.bin", 10 * 1024),
            ("small/d.txt", 4 * 1024),
            ("tiny/e.txt", 100),
        ],
    );
    prepare(dir.path(), &[&data]);
    dir
}

// Saves a layout that shows the map, changed as the test needs, for the window to start with.
fn map_shown(dir: &Path, change: impl FnOnce(&mut Layout)) {
    let mut layout = Layout::default();
    layout.map_mut().change(MapChange::Shown(true));
    change(&mut layout);
    layouts(dir).save(&layout).expect("saves");
}

pub(super) fn with_map(
    dir: &Path,
    change: impl FnOnce(&mut Layout),
) -> Harness<'static, EverythingApp> {
    map_shown(dir, change);
    open(dir)
}

fn tile(harness: &Harness<'_, EverythingApp>, label: &str) -> bool {
    harness.query_by_role_and_label(Role::Button, label).is_some()
}

fn tiles(harness: &Harness<'_, EverythingApp>) -> usize {
    harness
        .query_all_by_role(Role::Button)
        .filter(|node| node.accesskit_node().label().is_some_and(|label| label.contains(", ")))
        .count()
}

pub(super) fn saved(dir: &Path) -> Layout {
    layouts(dir).load().expect("loads")
}

// Clicks a number to edit it and steps it with an arrow key, as the keyboard does.
fn step_value(harness: &mut Harness<'_, EverythingApp>, label: &str, key: Key) {
    harness.get_by_role_and_label(Role::SpinButton, label).click();
    settle(harness);
    harness.key_press(key);
    harness.key_press(Key::Enter);
    settle(harness);
}

// A window whose map is measured only when the test lets the held jobs run.
fn held_map(dir: &Path, clock: &FakeClock, held: &HeldSpawner) -> Harness<'static, EverythingApp> {
    map_shown(dir, |_| {});
    let platform = Platform {
        clock: Arc::new(clock.clone()),
        desktop: Box::new(RecordingDesktop::default()),
        measurer: Measurer::new(Box::new(held.clone())),
        removals: removals(),
        summons: Box::new(FakeSummons::default()),
        tray: None::<Box<dyn Tray>>,
    };
    let app = app_with(dir, inline(dir, clock), Start::Normal, platform);
    let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
    settle_steps(&mut harness);
    harness
}

// A few frames: a window measuring its map asks for frames until the footprint comes.
fn settle_steps(harness: &mut Harness<'_, EverythingApp>) {
    for _frame in 0..4_u32 {
        harness.step();
    }
}

pub(super) fn click(harness: &mut Harness<'_, EverythingApp>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    settle(harness);
}

#[test]
fn the_size_map_shows_the_folders_of_the_listed_entries_by_size_and_hides_again() {
    let dir = drive();
    let mut harness = open(dir.path());
    assert!(!tile(&harness, "big, 70.0 KB"), "hidden at first");
    click(&mut harness, TOGGLE);
    for shown in ["big, 70.0 KB", "small, 4.00 KB", "tiny, 100 B"] {
        assert!(tile(&harness, shown), "{shown}");
    }
    assert!(saved(dir.path()).map().shown(), "the choice is kept");
    click(&mut harness, TOGGLE);
    assert!(!tile(&harness, "big, 70.0 KB"));
    assert!(!saved(dir.path()).map().shown());
}

#[test]
fn the_map_follows_the_search() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    type_into_search(&mut harness, "d.txt");
    assert!(tile(&harness, "d.txt, 4.00 KB"), "small alone is listed, so the map shows inside it");
    assert!(!tile(&harness, "big, 70.0 KB"));
}

#[test]
fn counting_weighs_and_labels_the_boxes_by_entries() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    click(&mut harness, "Count");
    assert!(tile(&harness, "big, 5 entries"), "big, a.bin, b.bin, inner and c.bin are listed");
    assert!(tile(&harness, "small, 2 entries"));
    assert_eq!(saved(dir.path()).map().measure(), Measure::Entries);
    click(&mut harness, "Size");
    assert!(tile(&harness, "big, 70.0 KB"));
}

#[test]
fn a_large_box_offers_more_levels_and_the_tiny_one_does_not() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Levels(1)));
    assert!(!tile(&harness, "a.bin, 40.0 KB"), "one level");
    assert!(tile(&harness, "Show more levels of big"));
    assert!(!tile(&harness, "Show more levels of tiny"), "barely visible");
    click(&mut harness, "Show more levels of big");
    assert!(tile(&harness, "a.bin, 40.0 KB") && tile(&harness, "inner, 10.0 KB"));
    click(&mut harness, "Show fewer levels of big");
    assert!(!tile(&harness, "a.bin, 40.0 KB"));
}

#[test]
fn levels_are_chosen_in_the_panel() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Levels(1)));
    assert!(!tile(&harness, "a.bin, 40.0 KB"), "one level");
    step_value(&mut harness, "Levels", Key::ArrowUp);
    assert!(tile(&harness, "a.bin, 40.0 KB"), "two levels show what big holds");
    assert_eq!(saved(dir.path()).map().levels(), 2);
}

#[test]
fn a_number_typed_into_the_panel_after_a_row_was_clicked_stays_there() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Levels(1)));
    harness.get_by_label("d.txt").click();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::SpinButton, "Levels").click();
    settle(&mut harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.event(Event::Text("2".to_owned()));
    harness.key_press(Key::Enter);
    settle(&mut harness);
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some(""));
    assert_eq!(saved(dir.path()).map().levels(), 2);
}

#[test]
fn boxes_are_chosen_in_the_panel_and_the_cap_cuts_the_deepest_level_first() {
    let dir = drive();
    let folders: Vec<String> =
        (0..30_u32).map(|number| format!("many-{number:02}/f.txt")).collect();
    let files: Vec<(&str, u64)> = folders.iter().map(|name| (name.as_str(), 1024)).collect();
    sized(&dir.path().join("data"), &files);
    let mut harness = with_map(dir.path(), |layout| {
        layout.map_mut().change(MapChange::Levels(3));
        layout.map_mut().change(MapChange::Boxes(11));
    });
    assert_eq!(tiles(&harness), 11, "ten folders and the rest of data");
    assert!(tile(&harness, "Other, 22.1 KB"), "the lightest 22 folders and tiny in one tile");
    assert!(!tile(&harness, "a.bin, 40.0 KB"), "no tiles left for what big holds");
    step_value(&mut harness, "Boxes", Key::ArrowDown);
    assert_eq!(tiles(&harness), 10);
    assert_eq!(saved(dir.path()).map().boxes(), 10);
}

#[test]
fn clicking_a_box_scrolls_the_list_to_its_first_entry_and_selects_it() {
    let dir = drive();
    let data = dir.path().join("data");
    let names: Vec<String> =
        (0..80_u32).map(|number| format!("aaa/file-{number:02}.txt")).collect();
    sized(&data, &names.iter().map(|name| (name.as_str(), 1)).collect::<Vec<_>>());
    let mut harness = with_map(dir.path(), |_| {});
    assert!(!visible(&harness, "small"), "far down the list");
    click(&mut harness, "small, 4.00 KB");
    assert!(visible(&harness, "small"), "scrolled into view");
    let app = harness.state_mut();
    let (snapshot, rows, selection) = app.controller.results_mut().view();
    let picked: Vec<&str> =
        selection.ordered(rows).into_iter().map(|id| snapshot.name(id)).collect();
    assert_eq!(picked, ["small"]);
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
fn while_a_new_search_is_measured_the_last_map_stays_and_says_so() {
    let dir = drive();
    let clock = FakeClock::default();
    let held = HeldSpawner::default();
    let mut harness = held_map(dir.path(), &clock, &held);
    held.run_all();
    settle_steps(&mut harness);
    assert!(tile(&harness, "big, 70.0 KB") && harness.query_by_label(MEASURING).is_none());
    type_into_search(&mut harness, "d.txt");
    assert!(tile(&harness, "big, 70.0 KB"), "the last map stays");
    assert!(harness.query_by_label(MEASURING).is_some());
    held.run_all();
    settle_steps(&mut harness);
    assert!(tile(&harness, "d.txt, 4.00 KB") && !tile(&harness, "big, 70.0 KB"));
}

#[test]
fn a_search_without_matches_leaves_nothing_to_map() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    type_into_search(&mut harness, "no such name");
    assert!(harness.query_by_label("Nothing listed").is_some());
    assert_eq!(tiles(&harness), 0);
}

#[test]
fn entries_that_take_up_no_space_are_told_and_counted_instead() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let data = dir.path().join("data");
    sized(&data, &[("a/empty.txt", 0), ("b/also-empty.txt", 0)]);
    prepare(dir.path(), &[&data]);
    let mut harness = with_map(dir.path(), |_| {});
    assert!(harness.query_by_label(NO_SPACE).is_some());
    assert_eq!(tiles(&harness), 0);
    click(&mut harness, "Count");
    assert!(harness.query_by_label(NO_SPACE).is_none());
    assert!(tile(&harness, "a, 2 entries"));
}
