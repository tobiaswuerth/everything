// The strip beside the list in narrow windows: the list keeps its room, and the scroll bar keeps
// its own beside the size map.

use eframe::egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::scroll::{letters, opened_at, pointer, scroll_bar};
use super::{EverythingApp, settle};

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
