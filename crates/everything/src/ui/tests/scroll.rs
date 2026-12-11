use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::epaint::Shape;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{EverythingApp, app, prepare, settle};
use crate::test_support::{InlineSpawner, tree};
use crate::ui::Start;

pub(super) const WIDE: f32 = 1800.0;

pub(super) fn opened(
    names: &[String],
    change: impl FnOnce(&Path),
) -> (Harness<'static, EverythingApp>, tempfile::TempDir) {
    opened_at(names, change, vec2(WIDE, 600.0))
}

pub(super) fn opened_at(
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

pub(super) fn numbered(prefixes: &[&str], each: usize) -> Vec<String> {
    prefixes
        .iter()
        .flat_map(|prefix| (0..each).map(move |number| format!("{prefix}-{number}.txt")))
        .collect()
}

pub(super) fn letters() -> Vec<String> {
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

pub(super) fn shown(harness: &Harness<'_, EverythingApp>, labels: &[&str]) -> Vec<bool> {
    labels.iter().map(|label| harness.query_by_label(label).is_some()).collect()
}

// The labels of the scroll map beside the scroll bar, from the top.
pub(super) fn beside(harness: &Harness<'_, EverythingApp>) -> Vec<String> {
    let Some(map) = harness.query_by_label("Scroll map") else { return Vec::new() };
    let column = map.rect().expand(1.0);
    harness
        .query_all_by_role(Role::Label)
        .filter(|node| column.contains_rect(node.rect()))
        .map(|node| node.accesskit_node().value().unwrap_or_default())
        .collect()
}
#[test]
fn the_strip_reaches_the_window_edge_and_its_bar_is_easy_to_grab() {
    let (harness, _dir) = opened(&letters(), |_| {});
    let (bar, strip) = (scroll_bar(&harness), harness.get_by_label("Scroll strip").rect());
    assert!(strip.right() >= WIDE - 4.0, "at the edge, not after the last column: {strip:?}");
    assert!(bar.left() >= strip.left() && bar.width() >= 12.0, "wide enough to grab: {bar:?}");
    let name = harness.get_by_role_and_label(Role::ColumnHeader, "Name, sorted ascending").rect();
    assert!(name.left() >= 8.0, "the list keeps its margin on the left: {name:?}");
}

pub(super) fn pointer(harness: &mut Harness<'_, EverythingApp>, at: Pos2, pressed: Option<bool>) {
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
