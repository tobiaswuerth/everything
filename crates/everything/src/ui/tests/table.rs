use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{EverythingApp, fixture, open, prepare, settle};
use crate::domain::layout::Layout;
use crate::domain::order::Column;
use crate::system::store::LayoutStore;
use crate::test_support::{tree, write_file};

const NAME: &str = "Name, sorted ascending";

fn layouts(dir: &Path) -> LayoutStore {
    LayoutStore::in_dir(&dir.join("appdata"))
}

fn header_width(harness: &Harness<'_, EverythingApp>, label: &str) -> f32 {
    harness.get_by_role_and_label(Role::ColumnHeader, label).rect().width()
}

fn saved_width(dir: &Path, column: Column) -> f32 {
    let layout = layouts(dir).load().expect("loads");
    layout.visible().find(|&(shown, _)| shown == column).map_or(f32::NAN, |(_, width)| width)
}

fn layout_file(dir: &Path) -> PathBuf {
    dir.join("appdata").join("layout.toml")
}

fn headers(harness: &Harness<'_, EverythingApp>) -> Vec<String> {
    let mut found: Vec<(f32, String)> = harness
        .query_all_by_role(Role::ColumnHeader)
        .map(|node| (node.rect().min.x, node.accesskit_node().label().unwrap_or_default()))
        .collect();
    found.sort_by(|left, right| left.0.total_cmp(&right.0));
    found.into_iter().map(|(_, label)| label).collect()
}

fn header_menu(harness: &mut Harness<'_, EverythingApp>, header: &str, item: (Role, &str)) {
    harness.get_by_role_and_label(Role::ColumnHeader, header).click_secondary();
    settle(harness);
    harness.get_by_role_and_label(item.0, item.1).click();
    settle(harness);
}

fn drag(harness: &mut Harness<'_, EverythingApp>, from: Pos2, to: Pos2) {
    let button = |pos: Pos2, pressed: bool| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for event in [Event::PointerMoved(from), button(from, true), Event::PointerMoved(to)] {
        harness.event(event);
        settle(harness);
    }
    harness.event(button(to, false));
    settle(harness);
}

fn harness_scroll(harness: &mut Harness<'_, EverythingApp>) {
    harness.get_by_label_contains("xxxxxxxx").scroll_down();
    harness.run_steps(5);
}

#[test]
fn long_names_are_cut_off_instead_of_widening_their_column() {
    let long = format!("data/{}.txt", "x".repeat(200));
    let dir = tree(&[&long]);
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut short = open(dir.path());
    harness_scroll(&mut short);
    let width = header_width(&short, NAME);
    drop(short);
    let mut layout = Layout::default();
    layout.set_width(Column::Name, 120.0);
    layouts(dir.path()).save(&layout).expect("saves");
    let mut narrow = open(dir.path());
    harness_scroll(&mut narrow);
    assert!(header_width(&narrow, NAME) < width, "the long name does not widen the column");
}

#[test]
fn saved_column_widths_are_used_on_start_and_not_written_again() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut layout = Layout::default();
    layout.set_width(Column::Path, 333.0);
    layouts(dir.path()).save(&layout).expect("saves");
    let before = fs::read(layout_file(dir.path())).expect("saved");
    drop(open(dir.path()));
    assert_eq!(fs::read(layout_file(dir.path())).expect("kept"), before, "used and not rewritten");
}

#[test]
fn dragging_a_column_edge_resizes_it_and_the_width_survives_a_restart() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let rect = harness.get_by_role_and_label(Role::ColumnHeader, "Path").rect();
    drag(&mut harness, rect.right_center(), rect.translate(vec2(60.0, 0.0)).right_center());
    drop(harness);
    assert!(saved_width(dir.path(), Column::Path).total_cmp(&440.0).is_eq());
    let before = fs::read(layout_file(dir.path())).expect("saved");
    drop(open(dir.path()));
    assert_eq!(fs::read(layout_file(dir.path())).expect("kept"), before, "no drift on restart");
}

#[test]
fn the_header_menu_hides_moves_and_resets_columns_and_the_choice_is_kept() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    header_menu(&mut harness, "Path", (Role::CheckBox, "Path"));
    assert_eq!(headers(&harness), [NAME, "Size", "Date Modified"]);
    header_menu(&mut harness, "Size", (Role::Button, "Move left"));
    assert_eq!(headers(&harness), ["Size", NAME, "Date Modified"]);
    assert!(header_width(&harness, "Size") < header_width(&harness, NAME), "widths move along");
    drop(harness);
    let mut reopened = open(dir.path());
    assert_eq!(headers(&reopened), ["Size", NAME, "Date Modified"]);
    header_menu(&mut reopened, "Size", (Role::Button, "Reset columns"));
    assert_eq!(headers(&reopened), [NAME, "Path", "Size", "Date Modified"]);
}

#[test]
fn a_damaged_layout_file_is_reported_until_the_columns_are_saved_again() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    write_file(&layout_file(dir.path()), b"columns = 5\n");
    let mut harness = open(dir.path());
    assert!(harness.query_by_label_contains("layout.toml is not valid").is_some());
    assert_eq!(headers(&harness), [NAME, "Path", "Size", "Date Modified"]);
    header_menu(&mut harness, "Path", (Role::CheckBox, "Path"));
    assert!(harness.query_by_label_contains("layout.toml is not valid").is_none());
}

#[test]
fn a_layout_that_cannot_be_saved_is_reported() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    fs::create_dir_all(layout_file(dir.path())).expect("block the file");
    let mut harness = open(dir.path());
    header_menu(&mut harness, "Path", (Role::CheckBox, "Path"));
    assert!(harness.query_by_label_contains("could not access").is_some());
}
