// The strip beside the list in narrow windows: the list keeps its room, and the scroll bar keeps
// its own beside the size map.

use eframe::egui::emath::Rangef;
use eframe::egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::scroll::{letters, opened_at, pointer, scroll_bar};
use super::{EverythingApp, layouts, settle};

// The room the list keeps however narrow the window.
const LIST_ROOM: f32 = 160.0;
// The strip's least width with its map: the gap, the least map and the bar.
const LEAST_STRIP: f32 = 78.0;

fn strip(harness: &Harness<'_, EverythingApp>) -> Rect {
    harness.get_by_label("Scroll strip").rect()
}

#[test]
fn a_strip_dragged_wide_in_a_narrow_window_leaves_the_list_its_room() {
    for width in [300.0, 400.0, 500.0] {
        let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(width, 600.0));
        let edge = strip(&harness).left_center();
        pointer(&mut harness, edge, Some(true));
        pointer(&mut harness, pos2(0.0, edge.y), None);
        pointer(&mut harness, pos2(0.0, edge.y), Some(false));
        let left = strip(&harness).left();
        assert!(left >= LIST_ROOM - 1.0, "{width}: the strip starts at {left}");
    }
}

#[test]
fn beside_the_size_map_in_a_narrow_window_the_bar_keeps_its_room() {
    for width in [450.0, 600.0] {
        let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(width, 600.0));
        harness.get_by_label("Size map").click();
        settle(&mut harness);
        let (strip, bar) = (strip(&harness), scroll_bar(&harness));
        let map = harness.get_by_label("Count").rect();
        assert!(bar.right() <= map.left(), "{width}: {bar:?} over the size map at {map:?}");
        assert!(strip.width() >= LEAST_STRIP - 0.5, "{width}: {strip:?}");
        assert!(strip.left() >= LIST_ROOM - 1.0, "{width}: the list ends at {}", strip.left());
    }
}

#[test]
fn a_window_too_narrow_for_the_size_map_keeps_it_until_there_is_room() {
    let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(300.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Count").is_none(), "no room for the size map");
    let strip = strip(&harness);
    assert!(strip.right() >= 299.0 && strip.left() >= LIST_ROOM - 1.0, "{strip:?}");
    let _wider = harness.set_size(vec2(700.0, 600.0));
    settle(&mut harness);
    assert!(harness.query_by_label("Count").is_some(), "shown once there is room");
}

#[test]
fn a_window_just_wide_enough_shows_the_size_map_at_its_least() {
    // 398 points: the list's room, the strip at its least and the map's least width, 160 points.
    let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(398.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let map = harness.query_by_label("Count").map(|node| node.rect());
    let bar = scroll_bar(&harness);
    assert!(map.is_some_and(|count| bar.right() <= count.left()), "{map:?} beside {bar:?}");
}

// The strip's width, and the size map's from the strip to the window's right edge.
fn widths(harness: &Harness<'_, EverythingApp>, window: f32) -> (f32, f32) {
    let strip = strip(harness);
    (strip.width(), Rangef::new(strip.right(), window).span())
}

#[test]
fn a_window_narrowed_for_a_moment_keeps_the_widths_chosen() {
    let (mut harness, dir) = opened_at(&letters(), |_| {}, vec2(1000.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let before = widths(&harness, 1000.0);
    let _narrow = harness.set_size(vec2(398.0, 600.0));
    settle(&mut harness);
    let _wide = harness.set_size(vec2(1000.0, 600.0));
    settle(&mut harness);
    assert_eq!(widths(&harness, 1000.0), before, "as before the window was narrowed");
    drop(harness);
    let kept = layouts(dir.path()).load().expect("loads");
    assert_eq!((kept.list().scroll_map_width(), kept.map().width()), (96.0, 360.0));
}

#[test]
fn dragging_the_size_maps_edge_widens_it_and_the_width_is_kept() {
    let (mut harness, dir) = opened_at(&letters(), |_| {}, vec2(1200.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let edge = pos2(strip(&harness).right() + 2.0, 300.0);
    pointer(&mut harness, edge, Some(true));
    pointer(&mut harness, pos2(edge.x - 100.0, edge.y), None);
    pointer(&mut harness, pos2(edge.x - 100.0, edge.y), Some(false));
    let (_, map) = widths(&harness, 1200.0);
    assert!((map - 460.0).abs() <= 2.0, "the map is {map} wide");
    drop(harness);
    let kept = layouts(dir.path()).load().expect("loads").map().width();
    assert!((kept - map).abs() <= 1.0, "{map} kept as {kept}");
}

#[test]
fn a_click_on_a_panels_edge_leaves_its_width() {
    let (mut harness, dir) = opened_at(&letters(), |_| {}, vec2(1000.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let before = widths(&harness, 1000.0);
    let edge = strip(&harness);
    for at in [pos2(edge.left() + 3.0, 300.0), pos2(edge.right() + 3.0, 300.0)] {
        pointer(&mut harness, at, Some(true));
        pointer(&mut harness, at, Some(false));
    }
    assert_eq!(widths(&harness, 1000.0), before, "as before the clicks");
    drop(harness);
    let kept = layouts(dir.path()).load().expect("loads");
    assert_eq!((kept.list().scroll_map_width(), kept.map().width()), (96.0, 360.0));
}

#[test]
fn a_drag_wider_than_a_narrow_window_allows_keeps_the_width_chosen() {
    let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(1400.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let chosen = strip(&harness).width();
    let _narrow = harness.set_size(vec2(500.0, 600.0));
    settle(&mut harness);
    let edge = strip(&harness).left_center();
    pointer(&mut harness, edge, Some(true));
    pointer(&mut harness, pos2(edge.x - 30.0, edge.y), None);
    pointer(&mut harness, pos2(edge.x - 30.0, edge.y), Some(false));
    let _wide = harness.set_size(vec2(1400.0, 600.0));
    settle(&mut harness);
    assert!(strip(&harness).width().total_cmp(&chosen).is_eq(), "{chosen} kept");
}

#[test]
fn two_drags_of_an_edge_each_move_it_as_far_as_the_pointer() {
    let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(1000.0, 600.0));
    let before = strip(&harness).width();
    for into in [1.0, 3.0] {
        let edge = pos2(strip(&harness).left() + into, 300.0);
        pointer(&mut harness, edge, Some(true));
        pointer(&mut harness, pos2(edge.x - 40.0, edge.y), None);
        pointer(&mut harness, pos2(edge.x - 40.0, edge.y), Some(false));
    }
    let after = strip(&harness).width();
    assert!((after - before - 80.0).abs() < 0.5, "{before} to {after}");
}
