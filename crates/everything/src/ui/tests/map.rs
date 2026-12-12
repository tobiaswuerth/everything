use std::fs::{self, File};
use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{EverythingApp, layouts, open, prepare, settle, type_into_search, visible};
use crate::domain::footprint::Measure;
use crate::domain::layout::{Layout, MapChange};
use crate::domain::search;

pub(super) const MEASURING: &str = "Measuring\u{2026}";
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
pub(super) fn map_shown(dir: &Path, change: impl FnOnce(&mut Layout)) {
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

pub(super) fn tile(harness: &Harness<'_, EverythingApp>, label: &str) -> bool {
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

// A few frames: a window measuring its map asks for frames until the footprint comes.
pub(super) fn settle_steps(harness: &mut Harness<'_, EverythingApp>) {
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
fn counting_weighs_and_labels_the_tiles_by_entries() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    click(&mut harness, "Count");
    assert!(tile(&harness, "big, 5 entries"), "big, a.bin, b.bin, inner and c.bin are listed");
    assert!(tile(&harness, "small, 2 entries"));
    assert_eq!(saved(dir.path()).map().measure(), Measure::Entries);
    click(&mut harness, "Size");
    assert!(tile(&harness, "big, 70.0 KB"));
}

// data with twelve folders of 10 KB, f00 to f11, each holding one file named like it.
fn twelve() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temporary folder");
    let data = dir.path().join("data");
    let names: Vec<String> =
        (0..12_u32).map(|number| format!("f{number:02}/f{number:02}.bin")).collect();
    sized(&data, &names.iter().map(|name| (name.as_str(), 10 * 1024)).collect::<Vec<_>>());
    prepare(dir.path(), &[&data]);
    dir
}

// The folders of twelve() that have tiles, and the files shown inside them.
fn shown_of_twelve(harness: &Harness<'_, EverythingApp>) -> (Vec<String>, Vec<String>) {
    let labels = |suffix: &str| -> Vec<String> {
        (0..12_u32)
            .map(|number| format!("f{number:02}{suffix}, 10.0 KB"))
            .filter(|label| tile(harness, label))
            .collect()
    };
    (labels(""), labels(".bin"))
}

fn menu_item(harness: &mut Harness<'_, EverythingApp>, tile: &str, item: &str) {
    harness.get_by_role_and_label(Role::Button, tile).click_secondary();
    settle(harness);
    click(harness, item);
}

#[test]
fn a_tile_s_menu_shows_its_folder_inside_and_reload_shows_the_map_as_at_first() {
    let dir = twelve();
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Tiles(10)));
    let (folders, files) = shown_of_twelve(&harness);
    assert_eq!((folders.len(), files.len()), (9, 0), "nine folders and the rest take every tile");
    assert!(tile(&harness, "Other, 30.0 KB"));
    menu_item(&mut harness, &folders[0], "Show inside");
    assert_eq!(shown_of_twelve(&harness).1.len(), 1, "its file shows inside it");
    assert_eq!(tiles(&harness), 11, "on a tile beyond the overview's");
    click(&mut harness, "Reload");
    assert_eq!(shown_of_twelve(&harness).1, Vec::<String>::new());
    harness.get_by_role_and_label(Role::Button, "Other, 30.0 KB").click_secondary();
    settle(&mut harness);
    let inside = harness.get_by_role_and_label(Role::Button, "Show inside");
    assert!(inside.accesskit_node().is_disabled(), "the rest of a folder is no folder to show");
}

#[test]
fn show_in_list_selects_the_tile_s_own_entry() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    menu_item(&mut harness, "c.bin, 10.0 KB", "Show in list");
    let app = harness.state_mut();
    let (snapshot, rows, selection) = app.controller.results_mut().view();
    let picked: Vec<&str> =
        selection.ordered(rows).into_iter().map(|id| snapshot.name(id)).collect();
    assert_eq!(picked, ["c.bin"], "not the folder that holds it");
}

#[test]
fn a_number_typed_into_the_panel_after_a_row_was_clicked_stays_there() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    harness.get_by_label("d.txt").click();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::SpinButton, "Tiles").click();
    settle(&mut harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.event(Event::Text("20".to_owned()));
    harness.key_press(Key::Enter);
    settle(&mut harness);
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some(""));
    assert_eq!(saved(dir.path()).map().tiles(), 20);
}

#[test]
fn tiles_are_chosen_in_the_panel_and_further_ones_show_a_folder_inside() {
    let dir = twelve();
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Tiles(11)));
    assert_eq!(tiles(&harness), 11, "ten folders and the rest of data");
    assert!(tile(&harness, "Other, 20.0 KB"));
    assert!(harness.query_by_role_and_label(Role::SpinButton, "Levels").is_none());
    step_value(&mut harness, "Tiles", Key::ArrowDown);
    assert_eq!(tiles(&harness), 10);
    assert_eq!(saved(dir.path()).map().tiles(), 10);
    for _more in 0..3_u8 {
        step_value(&mut harness, "Tiles", Key::ArrowUp);
    }
    let (folders, files) = shown_of_twelve(&harness);
    assert_eq!((folders.len(), files.len()), (12, 1), "every folder, and one shown inside");
}

#[test]
fn clicking_a_tile_scrolls_the_list_to_its_first_entry_and_selects_it() {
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

#[test]
fn filter_in_a_tiles_menu_lists_only_what_lies_in_its_folder() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    menu_item(&mut harness, "inner, 10.0 KB", "Filter");
    let inner = dir.path().join("data").join("big").join("inner");
    let searched = harness.get_by_role(Role::TextInput).value().unwrap_or_default();
    assert_eq!(searched, search::quoted(format!("{}\\", inner.display())));
    assert!(visible(&harness, "c.bin") && !visible(&harness, "a.bin"));
}

#[test]
fn filter_on_a_folder_tile_lists_what_it_holds_and_on_a_file_tile_what_its_folder_holds() {
    let dir = drive();
    let folder = dir.path().join("data").join("big");
    let wanted = search::quoted(format!("{}\\", folder.display()));
    // Big's own title, above the tiles it holds; the middle of a.bin's tile.
    let points = [("big, 70.0 KB", vec2(6.0, 6.0)), ("a.bin, 40.0 KB", Vec2::ZERO)];
    for (tile, offset) in points {
        let mut harness = with_map(dir.path(), |_| {});
        let rect = harness.get_by_role_and_label(Role::Button, tile).rect();
        let at = if offset == Vec2::ZERO { rect.center() } else { rect.left_top() + offset };
        for pressed in [true, false] {
            let button = PointerButton::Secondary;
            let event =
                Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE };
            harness.input_mut().events.extend([Event::PointerMoved(at), event]);
        }
        settle(&mut harness);
        click(&mut harness, "Filter");
        let searched = harness.get_by_role(Role::TextInput).value().unwrap_or_default();
        assert_eq!(searched, wanted, "{tile}");
    }
}
