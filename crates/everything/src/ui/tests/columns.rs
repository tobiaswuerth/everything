// How the columns share the list's room: locked columns keep their widths while the room changes.

use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Vec2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::table::{NAME, button, ends, fits, header_menu, header_width, hold};
use super::{EverythingApp, FRAME, app, fixture, prepare, settle};
use crate::test_support::InlineSpawner;
use crate::ui::Start;

const SHOWN: [&str; 4] = [NAME, "Path", "Size", "Date Modified"];

// Frames of a sixtieth of a second, so that two clicks fall within the double-click delay.
fn framed(dir: &Path, size: Vec2) -> Harness<'static, EverythingApp> {
    let started = app(dir, Box::new(InlineSpawner), Start::Normal);
    let mut harness =
        Harness::builder().with_step_dt(FRAME).with_size(size).build_eframe(move |_| started);
    settle(&mut harness);
    harness
}

fn widths(harness: &Harness<'_, EverythingApp>) -> [f32; 4] {
    SHOWN.map(|label| header_width(harness, label))
}

#[test]
fn dragging_the_size_maps_edge_leaves_the_locked_columns_as_wide_as_they_are() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1200.0, 600.0));
    header_menu(&mut harness, "Path", (Role::CheckBox, "Fit columns to window"));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let [_, path, size, modified] = widths(&harness);
    let edge = pos2(harness.get_by_label("Scroll strip").rect().right() + 2.0, 300.0);
    let to = pos2(edge.x - 150.0, edge.y);
    hold(&mut harness, edge, to);
    let [_, held_path, held_size, held_modified] = widths(&harness);
    assert_eq!((held_size, held_modified), (size, modified), "while the edge is held");
    assert!(held_path < path && fits(&harness), "{:?}", ends(&harness));
    harness.event(button(to, false));
    settle(&mut harness);
    let [_, _, kept_size, kept_modified] = widths(&harness);
    assert_eq!((kept_size, kept_modified), (size, modified), "once the edge is let go");
    assert!(fits(&harness), "{:?}", ends(&harness));
}

#[test]
fn a_narrower_list_takes_its_room_from_the_unlocked_columns_and_leaves_the_locked_ones() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1100.0, 600.0));
    let [name, path, size, modified] = widths(&harness);
    let _narrow = harness.set_size(vec2(700.0, 600.0));
    settle(&mut harness);
    let [narrow_name, narrow_path, narrow_size, narrow_modified] = widths(&harness);
    assert_eq!(
        (narrow_size, narrow_modified),
        (size, modified),
        "Size and Date Modified are locked"
    );
    assert!(narrow_path < path && (narrow_name - name).abs() <= 1.0, "the last unlocked first");
    let (columns, list) = ends(&harness);
    assert!(columns <= list + 1.0, "the columns end at {columns}, the list at {list}");
}

#[test]
fn when_every_column_is_locked_a_narrower_list_narrows_them_all_alike_until_there_is_room() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1100.0, 600.0));
    for column in [NAME, "Path"] {
        header_menu(&mut harness, column, (Role::CheckBox, "Lock width"));
    }
    let before = widths(&harness);
    let _narrow = harness.set_size(vec2(600.0, 600.0));
    settle(&mut harness);
    let narrow = widths(&harness);
    let shares = |all: [f32; 4]| all[0] / all[1];
    assert!(narrow.iter().zip(&before).all(|(now, was)| now < was), "{narrow:?} from {before:?}");
    assert!((shares(narrow) - shares(before)).abs() <= 0.02, "{narrow:?} from {before:?}");
    assert!(fits(&harness), "{:?}", ends(&harness));
    let _wide = harness.set_size(vec2(1100.0, 600.0));
    settle(&mut harness);
    assert_eq!(widths(&harness), before, "as wide as they were once there is room");
}
