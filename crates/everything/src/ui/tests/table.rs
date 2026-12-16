use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{
    EverythingApp, FRAME, app, fixture, layouts, open, prepare, row_order, settle, type_into_search,
};
use crate::domain::layout::Layout;
use crate::domain::order::Column;
use crate::test_support::{InlineSpawner, tree, write_file};
use crate::ui::Start;

pub(super) const NAME: &str = "Name, sorted ascending";

pub(super) fn header_width(harness: &Harness<'_, EverythingApp>, label: &str) -> f32 {
    harness.get_by_role_and_label(Role::ColumnHeader, label).rect().width()
}

fn saved_width(dir: &Path, column: Column) -> f32 {
    let mut layout = layouts(dir).load().expect("loads");
    layout
        .columns_mut()
        .visible()
        .find(|&(shown, _)| shown == column)
        .map_or(f32::NAN, |(_, width)| width)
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

pub(super) fn header_menu(
    harness: &mut Harness<'_, EverythingApp>,
    header: &str,
    item: (Role, &str),
) {
    harness.get_by_role_and_label(Role::ColumnHeader, header).click_secondary();
    settle(harness);
    harness.get_by_role_and_label(item.0, item.1).click();
    settle(harness);
}

pub(super) const fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

// Presses at one place and moves to the other, still pressed.
pub(super) fn hold(harness: &mut Harness<'_, EverythingApp>, from: Pos2, to: Pos2) {
    for event in [Event::PointerMoved(from), button(from, true), Event::PointerMoved(to)] {
        harness.event(event);
        settle(harness);
    }
}

fn drag(harness: &mut Harness<'_, EverythingApp>, from: Pos2, to: Pos2) {
    hold(harness, from, to);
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
    layout.columns_mut().set_width(Column::Name, 120.0);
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
    layout.columns_mut().set_width(Column::Path, 333.0);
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
    // Wide enough for the column to grow: no column can grow past the list's end.
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    let rect = harness.get_by_role_and_label(Role::ColumnHeader, "Path").rect();
    drag(&mut harness, rect.right_center(), rect.translate(vec2(60.0, 0.0)).right_center());
    drop(harness);
    assert!(saved_width(dir.path(), Column::Path).total_cmp(&390.0).is_eq());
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

#[test]
fn a_layout_that_could_not_be_saved_is_saved_at_exit_once_it_can_be() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let blocked = layout_file(dir.path());
    fs::create_dir_all(&blocked).expect("block the file");
    let mut harness = open(dir.path());
    header_menu(&mut harness, "Path", (Role::CheckBox, "Path"));
    assert!(harness.query_by_label_contains("could not access").is_some());
    fs::remove_dir(&blocked).expect("unblock the file");
    eframe::App::on_exit(harness.state_mut());
    let mut saved = layouts(dir.path()).load().expect("saved at exit");
    assert!(!saved.columns_mut().visible().any(|(column, _)| column == Column::Path));
}

#[test]
fn the_dates_made_and_the_types_show_once_their_columns_are_ticked_and_sort_by_type() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    header_menu(&mut harness, NAME, (Role::CheckBox, "Date Created"));
    header_menu(&mut harness, NAME, (Role::CheckBox, "Type"));
    assert_eq!(headers(&harness), [NAME, "Path", "Size", "Date Modified", "Date Created", "Type"]);
    type_into_search(&mut harness, "o");
    let types = |label| harness.query_all_by_label(label).count();
    assert_eq!((types("MP3"), types("TXT")), (1, 2), "Report.txt and report-old.txt");
    assert!(types("Folder") > 0, "docs");
    header_menu(&mut harness, "Path", (Role::CheckBox, "Path"));
    header_menu(&mut harness, "Date Modified", (Role::CheckBox, "Date Modified"));
    harness.get_by_role_and_label(Role::ColumnHeader, "Type").click();
    settle(&mut harness);
    let order = row_order(&harness, &["docs", "Report.txt", "song.mp3"]);
    assert_eq!(order, ["docs", "song.mp3", "Report.txt"], "folders, then MP3 before TXT");
    drop(harness);
    assert_eq!(headers(&open(dir.path())).len(), 4, "the choice is kept");
}

// Where the shown columns end, and where the list they lie in ends: at the strip right of it.
pub(super) fn ends(harness: &Harness<'_, EverythingApp>) -> (f32, f32) {
    let columns = harness.query_all_by_role(Role::ColumnHeader).map(|node| node.rect().max.x);
    let strip = harness.get_by_label("Scroll strip").rect().min.x;
    (columns.fold(0.0, f32::max), strip)
}

pub(super) fn fits(harness: &Harness<'_, EverythingApp>) -> bool {
    let (columns, list) = ends(harness);
    pos2(columns, 0.0).distance(pos2(list, 0.0)) <= 1.0
}

#[test]
fn fit_columns_now_makes_the_columns_as_wide_as_the_list_once() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    assert!(ends(&harness).0 < ends(&harness).1, "the default columns end short of the list");
    header_menu(&mut harness, "Path", (Role::Button, "Fit columns now"));
    assert!(fits(&harness), "{:?}", ends(&harness));
    let _wider = harness.set_size(vec2(1400.0, 600.0));
    settle(&mut harness);
    assert!(!fits(&harness), "once only: {:?}", ends(&harness));
}

#[test]
fn fit_columns_to_window_keeps_them_as_wide_as_the_list_and_the_choice_is_kept() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    header_menu(&mut harness, "Path", (Role::CheckBox, "Fit columns to window"));
    assert!(fits(&harness), "{:?}", ends(&harness));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    assert!(fits(&harness), "beside the map: {:?}", ends(&harness));
    let _wider = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    assert!(fits(&harness), "in a wider window: {:?}", ends(&harness));
    let rect = harness.get_by_role_and_label(Role::ColumnHeader, "Size").rect();
    drag(&mut harness, rect.right_center(), rect.translate(vec2(80.0, 0.0)).right_center());
    assert!(fits(&harness), "after a column is dragged: {:?}", ends(&harness));
    drop(harness);
    let mut reopened = open(dir.path());
    let _narrower = reopened.set_size(vec2(900.0, 600.0));
    settle(&mut reopened);
    assert!(fits(&reopened), "kept: {:?}", ends(&reopened));
}

// Double-clicks the right border of the column's header.
pub(super) fn double_click_border(harness: &mut Harness<'_, EverythingApp>, label: &str) {
    // Half a second first, so that the clicks start a series of their own.
    for _frame in 0..30_u32 {
        harness.step();
    }
    let border = harness.get_by_role_and_label(Role::ColumnHeader, label).rect().right_center();
    harness.event(Event::PointerMoved(border));
    harness.step();
    for pressed in [true, false, true, false] {
        harness.event(button(border, pressed));
        harness.step();
    }
    settle(harness);
}

#[test]
fn a_double_click_on_a_column_border_fits_the_column_to_its_content() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    // Frames of a sixtieth of a second, so that two clicks fall within the double-click delay.
    let started = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
    let mut harness = Harness::builder()
        .with_step_dt(FRAME)
        .with_size(vec2(1200.0, 600.0))
        .build_eframe(move |_| started);
    settle(&mut harness);
    let before = header_width(&harness, "Size");
    double_click_border(&mut harness, "Size");
    let shrunk = header_width(&harness, "Size");
    assert!(shrunk < before, "Size from {before} to {shrunk}");
    let root = dir.path().join("data").display().to_string();
    let rect = harness.get_by_role_and_label(Role::ColumnHeader, NAME).rect();
    drag(&mut harness, rect.right_center(), rect.translate(vec2(-150.0, 0.0)).right_center());
    double_click_border(&mut harness, NAME);
    // The root's path in full, as the Path of what it holds shows it.
    let named = harness.query_all_by_label(&root).map(|node| node.rect().width());
    let widest = named.fold(0.0, f32::max);
    let grown = header_width(&harness, NAME);
    assert!(grown >= widest && grown < widest + 30.0, "{grown} for a name {widest} wide");
    drop(harness);
    let reopened = open(dir.path());
    assert!((header_width(&reopened, NAME) - grown).abs() <= 1.0, "kept over a restart");
}

#[test]
fn no_column_can_be_dragged_behind_the_strip_beside_the_list() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    let rect = harness.get_by_role_and_label(Role::ColumnHeader, NAME).rect();
    let to = rect.translate(vec2(700.0, 0.0)).right_center();
    hold(&mut harness, rect.right_center(), to);
    let (held, edge) = ends(&harness);
    assert!(held <= edge + 1.0, "mid-drag the columns end at {held}, the list at {edge}");
    harness.event(button(to, false));
    settle(&mut harness);
    let (columns, list) = ends(&harness);
    assert!(columns <= list + 1.0, "the columns end at {columns}, the list at {list}");
    assert!(header_width(&harness, "Date Modified") > 0.0, "the last column still shows");
}

#[test]
fn columns_too_wide_for_a_narrowed_window_give_way_from_the_last_unlocked_one() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    let (name, modified) = (header_width(&harness, NAME), header_width(&harness, "Date Modified"));
    let _narrow = harness.set_size(vec2(700.0, 600.0));
    settle(&mut harness);
    let (columns, list) = ends(&harness);
    assert!(columns <= list + 1.0, "the columns end at {columns}, the list at {list}");
    assert!((header_width(&harness, NAME) - name).abs() <= 1.0, "the first column kept");
    let _widened = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    assert!((header_width(&harness, "Date Modified") - modified).abs() <= 1.0, "back as chosen");
}

#[test]
fn in_a_window_too_narrow_for_every_column_the_last_ones_step_out_of_view() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let _narrow = harness.set_size(vec2(260.0, 500.0));
    settle(&mut harness);
    let (columns, list) = ends(&harness);
    assert!(columns <= list + 1.0, "the columns end at {columns}, the list at {list}");
    assert!(harness.query_by_role_and_label(Role::ColumnHeader, NAME).is_some(), "the first stays");
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    assert!(harness.query_by_role_and_label(Role::ColumnHeader, "Date Modified").is_some());
}

#[test]
fn a_column_locked_in_its_menu_keeps_its_width_when_the_columns_are_fitted() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    header_menu(&mut harness, "Path", (Role::CheckBox, "Lock width"));
    let (path, size) = (header_width(&harness, "Path"), header_width(&harness, "Size"));
    header_menu(&mut harness, NAME, (Role::Button, "Fit columns now"));
    assert!(fits(&harness), "{:?}", ends(&harness));
    assert_eq!((header_width(&harness, "Path"), header_width(&harness, "Size")), (path, size));
}

#[test]
fn a_double_click_fit_makes_room_for_the_sort_arrow_of_the_sorted_column() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let started = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
    let mut harness = Harness::builder()
        .with_step_dt(FRAME)
        .with_size(vec2(1200.0, 600.0))
        .build_eframe(move |_| started);
    settle(&mut harness);
    // Status holds no text while every folder is readable, so its title sets its width.
    header_menu(&mut harness, NAME, (Role::CheckBox, "Status"));
    double_click_border(&mut harness, "Status");
    let plain = header_width(&harness, "Status");
    harness.get_by_role_and_label(Role::ColumnHeader, "Status").click();
    settle(&mut harness);
    double_click_border(&mut harness, "Status, sorted ascending");
    let sorted = header_width(&harness, "Status, sorted ascending");
    assert!(sorted >= plain + 8.0, "{plain} without the arrow, {sorted} with it");
}
