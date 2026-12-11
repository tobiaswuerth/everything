use core::time::Duration;
use std::fs::OpenOptions;
use std::path::Path;
use std::time::UNIX_EPOCH;

use eframe::egui::accesskit::Role;
use eframe::egui::epaint::Shape;
use eframe::egui::{Align2, Event, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{EverythingApp, app, prepare, settle};
use crate::test_support::{InlineSpawner, set_times, tree};
use crate::ui::Start;

const WIDE: f32 = 1800.0;

fn opened(
    names: &[String],
    change: impl FnOnce(&Path),
) -> (Harness<'static, EverythingApp>, tempfile::TempDir) {
    opened_at(names, change, vec2(WIDE, 600.0))
}

fn opened_at(
    names: &[String],
    change: impl FnOnce(&Path),
    size: Vec2,
) -> (Harness<'static, EverythingApp>, tempfile::TempDir) {
    let entries: Vec<String> = names.iter().map(|name| format!("many/{name}")).collect();
    let dir = tree(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    change(&dir.path().join("many"));
    prepare(dir.path(), &[&dir.path().join("many")]);
    let started = app(dir.path(), Box::new(InlineSpawner), Start::Normal);
    let mut harness = Harness::builder().with_size(size).build_eframe(move |_creation| started);
    settle(&mut harness);
    (harness, dir)
}

fn numbered(prefixes: &[&str], each: usize) -> Vec<String> {
    prefixes
        .iter()
        .flat_map(|prefix| (0..each).map(move |number| format!("{prefix}-{number}.txt")))
        .collect()
}

fn letters() -> Vec<String> {
    let mut first: Vec<String> = ('a'..='z').map(String::from).collect();
    first.push("1".to_owned());
    numbered(&first.iter().map(String::as_str).collect::<Vec<_>>(), 2)
}

// The vertical scroll bar of the list: the tall one.
pub(super) fn scroll_bar(harness: &Harness<'_, EverythingApp>) -> Rect {
    harness
        .query_all_by_role(Role::ScrollBar)
        .map(|bar| bar.rect())
        .find(|rect| rect.height() > rect.width())
        .expect("a vertical scroll bar")
}

fn use_scroll_bar(harness: &mut Harness<'_, EverythingApp>) {
    harness
        .query_all_by_role(Role::ScrollBar)
        .find(|bar| bar.rect().height() > bar.rect().width())
        .expect("a vertical scroll bar")
        .hover();
    settle(harness);
}

fn shown(harness: &Harness<'_, EverythingApp>, labels: &[&str]) -> Vec<bool> {
    labels.iter().map(|label| harness.query_by_label(label).is_some()).collect()
}

// The labels in the column beside the scroll bar, from the top; the list ends far left of it.
fn beside(harness: &Harness<'_, EverythingApp>) -> Vec<String> {
    let bar = scroll_bar(harness);
    let column =
        Align2::RIGHT_TOP.anchor_size(bar.left_top(), vec2(140.0, bar.height())).expand(1.0);
    harness
        .query_all_by_role(Role::Label)
        .filter(|node| column.contains_rect(node.rect()))
        .map(|node| node.accesskit_node().value().unwrap_or_default())
        .collect()
}
#[test]
fn the_scroll_bar_sits_at_the_window_edge_and_is_easy_to_grab() {
    let (harness, _dir) = opened(&letters(), |_| {});
    let bar = scroll_bar(&harness);
    assert!(bar.right() >= WIDE - 4.0, "at the edge, not after the last column: {bar:?}");
    assert!(bar.width() >= 12.0, "wide enough to grab: {bar:?}");
    let name = harness.get_by_role_and_label(Role::ColumnHeader, "Name, sorted ascending").rect();
    assert!(name.left() >= 8.0, "the list keeps its margin on the left: {name:?}");
}

fn pointer(harness: &mut Harness<'_, EverythingApp>, at: Pos2, pressed: Option<bool>) {
    harness.input_mut().events.push(Event::PointerMoved(at));
    if let Some(down) = pressed {
        let button = PointerButton::Primary;
        let event =
            Event::PointerButton { pos: at, button, pressed: down, modifiers: Modifiers::NONE };
        harness.input_mut().events.push(event);
    }
    settle(harness);
}

#[test]
fn labels_follow_a_drag_that_began_on_the_scroll_bar_but_not_a_press_elsewhere() {
    let (mut harness, _dir) = opened(&letters(), |_| {});
    let bar = scroll_bar(&harness);
    let row = pos2(100.0, bar.center().y);
    pointer(&mut harness, row, Some(true));
    assert_eq!(shown(&harness, &["M"]), [false], "pressed on a row");
    pointer(&mut harness, row, Some(false));
    pointer(&mut harness, bar.center(), Some(true));
    assert_eq!(shown(&harness, &["M"]), [true], "pressed on the bar");
    pointer(&mut harness, row, None);
    assert_eq!(shown(&harness, &["M"]), [true], "dragged off the bar");
    pointer(&mut harness, row, Some(false));
    assert_eq!(shown(&harness, &["M"]), [false], "released off the bar");
}

#[test]
fn the_handle_stays_long_enough_to_grab_in_a_long_list() {
    // Short enough that 60 rows would shrink the handle below the length it keeps.
    let (harness, _dir) = opened_at(&numbered(&["file"], 60), |_| {}, vec2(WIDE, 300.0));
    let bar = scroll_bar(&harness);
    let handle = harness
        .output()
        .shapes
        .iter()
        .filter_map(
            |clipped| if let Shape::Rect(rect) = &clipped.shape { Some(rect.rect) } else { None },
        )
        .filter(|rect| rect.left() >= bar.left() && rect.right() <= bar.right())
        .map(|rect| rect.height())
        .fold(f32::INFINITY, f32::min);
    assert!(handle >= 48.0, "{handle}");
}

#[test]
fn using_the_scroll_bar_shows_where_each_letter_begins() {
    let (mut harness, _dir) = opened(&letters(), |_| {});
    assert_eq!(shown(&harness, &["A", "M", "Z"]), [false; 3], "only while the bar is in use");
    use_scroll_bar(&mut harness);
    assert_eq!(shown(&harness, &["#", "A", "M", "Z"]), [true; 4], "# for names without a letter");
    harness.get_by_label("Settings").hover();
    settle(&mut harness);
    assert_eq!(shown(&harness, &["A", "M", "Z"]), [false; 3], "gone once the pointer leaves");
}

#[test]
fn sorted_by_date_the_scroll_bar_shows_years() {
    let names = numbered(&["old", "new", "odd"], 17);
    let (mut harness, _dir) = opened(&names, |many| {
        for name in &names {
            let seconds = if name.starts_with("old") {
                1_560_000_000
            } else if name.starts_with("new") {
                1_718_000_000
            } else {
                900_000_000_000
            };
            let when = UNIX_EPOCH + Duration::from_secs(seconds);
            set_times(&many.join(name), when, when);
        }
    });
    harness.get_by_role_and_label(Role::ColumnHeader, "Date Modified").click();
    settle(&mut harness);
    use_scroll_bar(&mut harness);
    assert_eq!(beside(&harness), ["2019", "2024"], "and none for a year too far");
}

#[test]
fn sorted_by_path_the_scroll_bar_shows_the_folders_below_the_indexed_one() {
    let names: Vec<String> = ["alpha", "beta", "gamma"]
        .iter()
        .flat_map(|folder| {
            (0..18_u32).map(move |number| {
                let deep = if number.is_multiple_of(3) { "deep/" } else { "" };
                format!("{folder}/{deep}file-{number}.txt")
            })
        })
        .collect();
    let (mut harness, _dir) = opened(&names, |_| {});
    harness.get_by_role_and_label(Role::ColumnHeader, "Path").click();
    settle(&mut harness);
    let folders = ["alpha", "beta", "gamma", "deep"];
    let count = |shown_now: &Harness<'_, EverythingApp>| {
        folders.map(|folder| shown_now.query_all_by_label(folder).count())
    };
    let rows = count(&harness);
    use_scroll_bar(&mut harness);
    let labelled = count(&harness);
    let added: Vec<usize> =
        rows.iter().zip(labelled).map(|(before, after)| after.saturating_sub(*before)).collect();
    assert_eq!(added, [1, 1, 1, 0], "each top folder once, a folder within one never");
}

#[test]
fn sorted_by_size_the_scroll_bar_shows_units() {
    let names = numbered(&["big", "mid", "small"], 16);
    let (mut harness, _dir) = opened(&names, |many| {
        for name in &names {
            let length = if name.starts_with("big") {
                2_u64 << 20_u32
            } else if name.starts_with("mid") {
                10_u64 << 10_u32
            } else {
                100_u64
            };
            let file = OpenOptions::new().write(true).open(many.join(name)).expect("opened");
            file.set_len(length).expect("sized");
        }
    });
    harness.get_by_role_and_label(Role::ColumnHeader, "Size").click();
    settle(&mut harness);
    use_scroll_bar(&mut harness);
    assert_eq!(shown(&harness, &["MB", "KB", "B"]), [true; 3]);
}

#[test]
fn a_list_that_fits_its_view_gets_no_labels_since_nothing_scrolls() {
    let (mut harness, _dir) = opened(&numbered(&["x", "y"], 2), |_| {});
    use_scroll_bar(&mut harness);
    assert_eq!(shown(&harness, &["X", "Y"]), [false; 2]);
}

// Shows a hidden column through a header's menu, then sorts the list by it.
fn sorted_by_shown(harness: &mut Harness<'_, EverythingApp>, column: &str) {
    harness.get_by_role_and_label(Role::ColumnHeader, "Name, sorted ascending").click_secondary();
    settle(harness);
    harness.get_by_role_and_label(Role::CheckBox, column).click();
    settle(harness);
    harness.get_by_role_and_label(Role::ColumnHeader, column).click();
    settle(harness);
}

#[test]
fn sorted_by_date_created_the_scroll_bar_shows_the_years_entries_were_made() {
    let names = numbered(&["old", "new"], 24);
    let (mut harness, _dir) = opened(&names, |many| {
        let changed = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for name in &names {
            let seconds = if name.starts_with("old") { 1_560_000_000 } else { 1_718_000_000 };
            set_times(&many.join(name), UNIX_EPOCH + Duration::from_secs(seconds), changed);
        }
    });
    sorted_by_shown(&mut harness, "Date Created");
    use_scroll_bar(&mut harness);
    let years = beside(&harness);
    let made: Vec<&String> =
        years.iter().filter(|year| ["2019", "2024"].contains(&year.as_str())).collect();
    assert_eq!(made, ["2019", "2024"], "{years:?}");
}

#[test]
fn sorted_by_type_the_scroll_bar_shows_the_types() {
    let names: Vec<String> = ["doc", "mp3", "txt"]
        .iter()
        .flat_map(|kind| (0..18_u32).map(move |number| format!("file-{number}.{kind}")))
        .collect();
    let (mut harness, _dir) = opened(&names, |_| {});
    sorted_by_shown(&mut harness, "Type");
    use_scroll_bar(&mut harness);
    let types = beside(&harness);
    let files: Vec<&String> = types.iter().filter(|kind| kind.len() == 3).collect();
    assert_eq!(files, ["DOC", "MP3", "TXT"], "{types:?}");
}
