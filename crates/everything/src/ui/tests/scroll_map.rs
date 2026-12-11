// The scroll map beside the list's scroll bar, and the bar in the strip between the list and the
// size map.

use core::time::Duration;
use std::fs::OpenOptions;
use std::time::UNIX_EPOCH;

use eframe::egui::accesskit::Role;
use eframe::egui::epaint::Shape;
use eframe::egui::{Color32, Rect, Rgba, Theme, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::scroll::{beside, letters, numbered, opened, opened_at, pointer, scroll_bar, shown};
use super::{EverythingApp, settle};
use crate::test_support::set_times;

const SETTING: &str = "Show a map of the sorted column beside the list's scroll bar";

fn sort_by(harness: &mut Harness<'_, EverythingApp>, header: &str) {
    harness.get_by_role_and_label(Role::ColumnHeader, header).click();
    settle(harness);
}

#[test]
fn the_map_shows_where_each_letter_begins_whether_or_not_the_bar_is_in_use() {
    let (mut harness, _dir) = opened(&letters(), |_| {});
    let marked = beside(&harness);
    for letter in ["#", "A", "M", "Z"] {
        assert!(marked.contains(&letter.to_owned()), "{letter} in {marked:?}");
    }
    harness.get_by_label("Settings").hover();
    settle(&mut harness);
    assert_eq!(beside(&harness), marked, "still there with the pointer elsewhere");
}

#[test]
fn the_labels_start_right_of_the_ticks_on_one_line() {
    let (harness, _dir) = opened(&letters(), |_| {});
    let map = harness.get_by_label("Scroll map").rect();
    let lefts: Vec<f32> = harness
        .query_all_by_role(Role::Label)
        .map(|node| node.rect())
        .filter(|rect| map.contains_rect(*rect))
        .map(|rect| rect.left())
        .collect();
    assert!(lefts.len() > 10, "{lefts:?}");
    let first = lefts.first().copied().unwrap_or_default();
    assert!(lefts.iter().all(|left| left.total_cmp(&first).is_eq()), "aligned: {lefts:?}");
    assert!(first >= map.left() + 9.0, "past the longest tick: {first}");
    assert!(map.right() <= scroll_bar(&harness).left(), "the bar right of the map: {map:?}");
}

#[test]
fn dragging_the_strip_edge_widens_the_map_and_the_width_is_kept() {
    let (mut harness, dir) = opened(&letters(), |_| {});
    let before = harness.get_by_label("Scroll map").rect().width();
    let edge = harness.get_by_label("Scroll strip").rect().left_center();
    pointer(&mut harness, edge, Some(true));
    pointer(&mut harness, pos2(edge.x - 80.0, edge.y), None);
    pointer(&mut harness, pos2(edge.x - 80.0, edge.y), Some(false));
    let wider = harness.get_by_label("Scroll map").rect().width();
    assert!((wider - before - 80.0).abs() <= 2.0, "{before} to {wider}");
    drop(harness);
    let reopened = super::open(dir.path());
    let kept = reopened.get_by_label("Scroll map").rect().width();
    assert!((kept - wider).abs() <= 1.0, "{wider} kept as {kept}");
}

#[test]
fn a_list_that_fits_its_view_gets_no_marks_since_nothing_scrolls() {
    let (harness, _dir) = opened(&numbered(&["x", "y"], 2), |_| {});
    assert_eq!(shown(&harness, &["X", "Y"]), [false; 2]);
    assert!(harness.query_by_label("Scroll map").is_some(), "the map is there all the same");
}

#[test]
fn sorted_by_date_the_map_shows_years_and_no_date_where_none_is_known() {
    let names = numbered(&["old", "new", "odd", "none"], 17);
    let (mut harness, _dir) = opened(&names, |many| {
        for name in &names {
            let seconds = match name.split('-').next() {
                Some("old") => 1_560_000_000,
                Some("new") => 1_718_000_000,
                Some("none") => 0,
                _ => 900_000_000_000,
            };
            let when = UNIX_EPOCH + Duration::from_secs(seconds);
            set_times(&many.join(name), when, when);
        }
    });
    sort_by(&mut harness, "Date Modified");
    let marked = beside(&harness);
    assert_eq!(marked.last().map(String::as_str), Some("No date"), "last: {marked:?}");
    assert!(marked.contains(&"2019".to_owned()) && marked.contains(&"2024".to_owned()));
    assert!(!marked.iter().any(|mark| mark.starts_with("28")), "none for a year too far");
}

#[test]
fn sorted_by_path_the_map_shows_the_top_folders_and_those_within_them() {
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
    sort_by(&mut harness, "Path");
    let marked = beside(&harness);
    let count = |folder: &str| marked.iter().filter(|mark| *mark == folder).count();
    assert_eq!([count("alpha"), count("beta"), count("gamma")], [1, 1, 1], "{marked:?}");
    assert!(count("deep") >= 1, "the folders within them too: {marked:?}");
}

#[test]
fn sorted_by_size_the_map_shows_round_sizes() {
    let names = numbered(&["big", "mid", "small"], 16);
    let (mut harness, _dir) = opened(&names, |many| {
        for name in &names {
            let length = match name.split('-').next() {
                Some("big") => 2_u64 << 20_u32,
                Some("mid") => 10_u64 << 10_u32,
                _ => 100,
            };
            let file = OpenOptions::new().write(true).open(many.join(name)).expect("opened");
            file.set_len(length).expect("sized");
        }
    });
    sort_by(&mut harness, "Size");
    let marked = beside(&harness);
    for size in ["100 B", "10 KB", "1 MB"] {
        assert!(marked.contains(&size.to_owned()), "{size} in {marked:?}");
    }
}

#[test]
fn hovering_the_map_brings_finer_marks_around_the_pointer() {
    let names: Vec<String> = ('a'..='e')
        .flat_map(|first| ('a'..='z').map(move |second| format!("{first}{second}-0.txt")))
        .collect();
    let (mut harness, _dir) = opened(&names, |_| {});
    let fine = |shown_now: &Harness<'_, EverythingApp>| {
        beside(shown_now).iter().filter(|mark| mark.len() == 2 && mark.starts_with('C')).count()
    };
    let before = fine(&harness);
    let map = harness.get_by_label("Scroll map").rect();
    pointer(&mut harness, map.center(), None);
    assert!(fine(&harness) > before, "{} after {before}", fine(&harness));
}

#[test]
fn while_the_handle_is_dragged_the_map_stays_magnified_beside_the_pointer() {
    let names: Vec<String> = ('a'..='e')
        .flat_map(|first| ('a'..='z').map(move |second| format!("{first}{second}-0.txt")))
        .collect();
    let (mut harness, _dir) = opened(&names, |_| {});
    let fine = |shown_now: &Harness<'_, EverythingApp>| {
        beside(shown_now).iter().filter(|mark| mark.len() == 2 && mark.starts_with('A')).count()
    };
    let before = fine(&harness);
    let grip = handle(&harness).center();
    pointer(&mut harness, grip, Some(true));
    pointer(&mut harness, pos2(grip.x - 400.0, grip.y), None);
    assert!(
        fine(&harness) > before,
        "{} after {before}, the pointer over the list",
        fine(&harness)
    );
    pointer(&mut harness, pos2(grip.x - 400.0, grip.y), Some(false));
}

#[test]
fn a_click_on_a_mark_scrolls_the_list_to_where_it_begins() {
    let (mut harness, _dir) = opened(&numbered(&["a", "m", "w"], 30), |_| {});
    assert!(harness.query_by_label("w-0.txt").is_none(), "not in view yet");
    let mark = harness
        .query_all_by_role(Role::Label)
        .find(|node| node.accesskit_node().value().as_deref() == Some("W"))
        .expect("a mark for W")
        .rect();
    pointer(&mut harness, mark.center(), Some(true));
    pointer(&mut harness, mark.center(), Some(false));
    assert!(harness.query_by_label("w-0.txt").is_some(), "W's first row in view");
}

#[test]
fn dragging_the_handle_scrolls_the_list() {
    let (mut harness, _dir) = opened(&numbered(&["a", "z"], 40), |_| {});
    let bar = scroll_bar(&harness);
    let top = pos2(bar.center().x, bar.top() + 20.0);
    pointer(&mut harness, top, Some(true));
    pointer(&mut harness, pos2(top.x, bar.bottom()), None);
    pointer(&mut harness, pos2(top.x, bar.bottom()), Some(false));
    assert!(harness.query_by_label("z-39.txt").is_some(), "scrolled to the end");
    assert!(harness.query_by_label("a-0.txt").is_none());
}

// The handle: the smallest rectangle painted within the bar.
fn handle(harness: &Harness<'_, EverythingApp>) -> Rect {
    let bar = scroll_bar(harness);
    harness
        .output()
        .shapes
        .iter()
        .filter_map(
            |clipped| {
                if let Shape::Rect(rect) = &clipped.shape { Some(rect.rect) } else { None }
            },
        )
        .filter(|rect| bar.contains_rect(*rect))
        .min_by(|left, right| left.height().total_cmp(&right.height()))
        .expect("a handle")
}

#[test]
fn a_dragged_handle_stays_held_where_it_was_grabbed() {
    let (mut harness, _dir) = opened(&numbered(&["a", "z"], 40), |_| {});
    let before = handle(&harness);
    let grip = pos2(before.center().x, before.top() + 4.0);
    pointer(&mut harness, grip, Some(true));
    pointer(&mut harness, pos2(grip.x, grip.y + 60.0), None);
    let after = handle(&harness);
    pointer(&mut harness, pos2(grip.x, grip.y + 60.0), Some(false));
    let moved = after.top() - before.top();
    assert!((moved - 60.0).abs() <= 2.0, "moved {moved} with the pointer, not to its middle");
}

#[test]
fn a_click_on_the_map_between_marks_scrolls_to_the_row_seen_there() {
    let (mut harness, _dir) = opened(&numbered(&["a", "z"], 40), |_| {});
    let map = harness.get_by_label("Scroll map").rect();
    let low = pos2(map.left() + 4.0, map.bottom() - 4.0);
    pointer(&mut harness, low, Some(true));
    pointer(&mut harness, low, Some(false));
    assert!(harness.query_by_label("z-39.txt").is_some(), "the end of the list in view");
}

#[test]
fn a_press_on_the_track_beside_the_handle_brings_the_handle_there() {
    let (mut harness, _dir) = opened(&numbered(&["a", "z"], 40), |_| {});
    let bar = scroll_bar(&harness);
    let low = pos2(bar.center().x, bar.bottom() - 10.0);
    pointer(&mut harness, low, Some(true));
    pointer(&mut harness, low, Some(false));
    assert!(harness.query_by_label("z-39.txt").is_some(), "scrolled to the end");
    assert!(harness.query_by_label("a-0.txt").is_none());
}

#[test]
fn beside_the_size_map_the_strip_lies_between_the_list_and_the_map() {
    let (mut harness, _dir) = opened_at(&letters(), |_| {}, vec2(1000.0, 600.0));
    harness.get_by_label("Size map").click();
    settle(&mut harness);
    let (bar, map) = (scroll_bar(&harness), harness.get_by_label("Scroll map").rect());
    let panel = harness.get_by_label("Count").rect();
    assert!(map.right() <= bar.left() && bar.right() <= panel.left(), "{map:?} {bar:?} {panel:?}");
    assert!(bar.left() > 0.0 && bar.right() <= 1000.0, "in view");
}

#[test]
fn the_map_can_be_turned_off_in_the_settings_and_stays_off() {
    let (mut harness, dir) = opened(&letters(), |_| {});
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::CheckBox, SETTING).click();
    settle(&mut harness);
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Scroll map").is_none());
    assert!(beside(&harness).is_empty() && scroll_bar(&harness).width() >= 12.0, "the bar alone");
    drop(harness);
    let reopened = super::open(dir.path());
    assert!(reopened.query_by_label("Scroll map").is_none(), "kept");
}

// The colour of the largest and the smallest rectangle painted within the bar: its track and its
// handle.
fn track_and_handle(harness: &Harness<'_, EverythingApp>) -> (Color32, Color32) {
    let bar = scroll_bar(harness);
    let mut painted: Vec<(Rect, Color32)> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let Shape::Rect(rect) = &clipped.shape { Some((rect.rect, rect.fill)) } else { None }
        })
        .filter(|&(rect, _)| bar.contains_rect(rect))
        .collect();
    painted.sort_by(|left, right| left.0.height().total_cmp(&right.0.height()));
    let handle = painted.first().expect("a handle").1;
    let track = painted.last().expect("a track").1;
    (track, handle)
}

// Whether two colours differ in light at least as much as WCAG 2.1 asks of the parts of a control,
// 3 to 1: the lighter's luminance plus 0.05 at least thrice the darker's plus 0.05.
fn stands_out(one: Color32, other: Color32) -> bool {
    let luminance = |colour: Color32| {
        let linear = Rgba::from(colour);
        0.2126_f32.mul_add(
            linear.r(),
            0.7152_f32.mul_add(linear.g(), 0.0722_f32.mul_add(linear.b(), 0.0)),
        )
    };
    let (lighter, darker) =
        (luminance(one).max(luminance(other)), luminance(one).min(luminance(other)));
    3.0_f32.mul_add(darker, 0.15) <= lighter.max(0.0).mul_add(1.0, 0.05)
}

#[test]
fn the_handle_stands_out_from_its_track_in_both_themes() {
    let (mut harness, _dir) = opened(&letters(), |_| {});
    let (light_track, light_handle) = track_and_handle(&harness);
    assert!(stands_out(light_track, light_handle), "light: {light_track:?} and {light_handle:?}");
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    harness.get_by_label("Dark").click();
    settle(&mut harness);
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert_eq!(harness.ctx.theme(), Theme::Dark);
    let (track, handle) = track_and_handle(&harness);
    assert_ne!(track, light_track, "painted dark");
    assert!(stands_out(track, handle), "dark: {track:?} and {handle:?}");
}

#[test]
fn the_handle_darkens_under_the_pointer() {
    let (mut harness, _dir) = opened(&letters(), |_| {});
    let (track, rest) = track_and_handle(&harness);
    let middle = handle(&harness).center();
    pointer(&mut harness, middle, None);
    let (_, hovered) = track_and_handle(&harness);
    assert_ne!(hovered, rest, "the handle answers the pointer");
    assert!(stands_out(track, hovered), "{track:?} and {hovered:?}");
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
fn sorted_by_date_created_the_map_shows_the_years_entries_were_made() {
    let names = numbered(&["old", "new"], 24);
    let (mut harness, _dir) = opened(&names, |many| {
        let changed = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for name in &names {
            let seconds = if name.starts_with("old") { 1_560_000_000 } else { 1_718_000_000 };
            set_times(&many.join(name), UNIX_EPOCH + Duration::from_secs(seconds), changed);
        }
    });
    sorted_by_shown(&mut harness, "Date Created");
    let years = beside(&harness);
    let made: Vec<&String> =
        years.iter().filter(|year| ["2019", "2024"].contains(&year.as_str())).collect();
    assert_eq!(made, ["2019", "2024"], "{years:?}");
}

#[test]
fn sorted_by_type_the_map_shows_the_types() {
    let names: Vec<String> = ["doc", "mp3", "txt"]
        .iter()
        .flat_map(|kind| (0..18_u32).map(move |number| format!("file-{number}.{kind}")))
        .collect();
    let (mut harness, _dir) = opened(&names, |_| {});
    sorted_by_shown(&mut harness, "Type");
    let types = beside(&harness);
    let files: Vec<&String> = types.iter().filter(|kind| kind.len() == 3).collect();
    assert_eq!(files, ["DOC", "MP3", "TXT"], "{types:?}");
}

#[test]
fn sorted_by_status_the_map_marks_nothing() {
    let (mut harness, _dir) = opened(&letters(), |_| {});
    assert!(!beside(&harness).is_empty(), "marked while sorted by name");
    sorted_by_shown(&mut harness, "Status");
    assert_eq!(beside(&harness), Vec::<String>::new());
}
