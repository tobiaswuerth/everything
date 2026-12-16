// How the columns share the list's room: locked columns keep their widths while the room changes,
// and a double-click on a column's border fits it to every row of the list, taking the room it
// needs from the unlocked columns.

use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Color32, TextStyle, Vec2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::table::{
    NAME, button, double_click_border, ends, fits, header_menu, header_width, hold,
};
use super::{EverythingApp, FRAME, app, fixture, prepare, settle};
use crate::test_support::{InlineSpawner, tree};
use crate::ui::Start;

const LONG: &str = "a name far wider than the Name column is at first, so that it is cut off.txt";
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

// How wide a text is in the list's font.
fn text_width(harness: &Harness<'_, EverythingApp>, text: &str) -> f32 {
    let font = TextStyle::Body.resolve(&harness.ctx.global_style());
    let galley =
        harness.ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, Color32::WHITE));
    galley.size().x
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
fn a_panels_edge_dragged_far_and_back_leaves_the_columns_as_wide_as_they_were() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1100.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let before = widths(&harness);
    for map in [true, false] {
        let edge = |window: &Harness<'_, EverythingApp>| {
            let strip = window.get_by_label("Scroll strip").rect();
            pos2(if map { strip.right() + 2.0 } else { strip.left() + 1.0 }, 300.0)
        };
        let start = edge(&harness);
        let to = pos2(start.x - 300.0, start.y);
        hold(&mut harness, start, to);
        harness.event(button(to, false));
        settle(&mut harness);
        let back = edge(&harness);
        hold(&mut harness, back, start);
        harness.event(button(start, false));
        settle(&mut harness);
        assert_eq!(widths(&harness), before, "the map's edge: {map}");
    }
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

#[test]
fn a_double_click_fits_a_column_to_every_row_of_the_list_not_only_those_in_view() {
    let mut entries: Vec<String> =
        (0..80_u32).map(|number| format!("data/a-{number:02}.txt")).collect();
    entries.push(format!("data/z \u{fc}ber {LONG}"));
    let dir = tree(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1400.0, 600.0));
    let last = format!("z \u{fc}ber {LONG}");
    assert!(harness.query_by_label(&last).is_none(), "the long name is out of view");
    double_click_border(&mut harness, NAME);
    let needed = text_width(&harness, &last);
    let fitted = header_width(&harness, NAME);
    assert!(fitted >= needed && fitted < needed + 30.0, "{fitted} for a name {needed} wide");
}

#[test]
fn a_double_click_fits_a_column_to_its_widest_row_and_not_merely_to_its_longest() {
    let narrow = "i".repeat(60);
    let wide = format!("{}.txt", "W".repeat(40));
    let mut entries: Vec<String> =
        (0..10_u32).map(|number| format!("data/{narrow}{number}")).collect();
    entries.push(format!("data/{wide}"));
    let dir = tree(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1400.0, 600.0));
    double_click_border(&mut harness, NAME);
    let needed = text_width(&harness, &wide);
    let fitted = header_width(&harness, NAME);
    assert!(fitted >= needed && fitted < needed + 30.0, "{fitted} for a name {needed} wide");
}

#[test]
fn a_double_click_fits_a_column_no_wider_than_its_text_as_laid_out() {
    let kerned = format!("{}.txt", "AVAVAVToToToWAWAWA".repeat(5));
    let marked = format!("e{}.txt", "\u{301}".repeat(60));
    let dir = tree(&[&format!("data/{kerned}"), &format!("data/{marked}")]);
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1400.0, 600.0));
    double_click_border(&mut harness, NAME);
    let needed = text_width(&harness, &kerned).max(text_width(&harness, &marked));
    let fitted = header_width(&harness, NAME);
    assert!(fitted >= needed && fitted < needed + 30.0, "{fitted} for names {needed} wide");
}

#[test]
fn a_double_click_fits_a_column_to_many_equally_wide_names_no_wider_than_they_are() {
    let kerned = "AVAVAVToToToWAWAWA".repeat(8);
    let mut entries: Vec<String> =
        (0..64_u32).map(|number| format!("data/{kerned}{number:02}")).collect();
    entries.push("data/short.txt".to_owned());
    let dir = tree(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = framed(dir.path(), vec2(1600.0, 600.0));
    double_click_border(&mut harness, NAME);
    let needed = text_width(&harness, &format!("{kerned}00"));
    let fitted = header_width(&harness, NAME);
    assert!(fitted >= needed && fitted < needed + 30.0, "{fitted} for names {needed} wide");
}

#[test]
fn a_double_click_in_columns_that_fill_the_list_takes_the_room_from_the_other_unlocked_ones() {
    for (fit, role) in
        [("Fit columns now", Role::Button), ("Fit columns to window", Role::CheckBox)]
    {
        let dir = tree(&[&format!("data/{LONG}"), "data/short.txt"]);
        prepare(dir.path(), &[&dir.path().join("data")]);
        let mut harness = framed(dir.path(), vec2(1000.0, 600.0));
        header_menu(&mut harness, "Path", (role, fit));
        assert!(fits(&harness), "{fit}: {:?}", ends(&harness));
        let [_, path, size, modified] = widths(&harness);
        double_click_border(&mut harness, NAME);
        let needed = text_width(&harness, LONG);
        let [name, narrowed, kept_size, kept_modified] = widths(&harness);
        assert!(name >= needed && name < needed + 30.0, "{fit}: {name} for {needed}");
        assert!(narrowed < path, "{fit}: Path gave way from {path} to {narrowed}");
        assert_eq!((kept_size, kept_modified), (size, modified), "{fit}: the locked ones kept");
        assert!(fits(&harness), "{fit}: {:?}", ends(&harness));
    }
}
