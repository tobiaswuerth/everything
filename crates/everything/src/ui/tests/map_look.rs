use std::path::PathBuf;

use eframe::egui::accesskit::Role;
use eframe::egui::{Align2, Event, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::map::{click, drive, saved, sized, with_map};
use super::scroll::scroll_bar;
use super::{EverythingApp, hover_for_tip, prepare, settle, visible};
use crate::domain::layout::MapChange;

fn drag(harness: &mut Harness<'_, EverythingApp>, from: Pos2, to: Pos2) {
    for event in [
        Event::PointerMoved(from),
        Event::PointerButton {
            pos: from,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
    ] {
        harness.event(event);
    }
    harness.step();
    for event in [
        Event::PointerMoved(to),
        Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ] {
        harness.event(event);
        harness.step();
    }
    settle(harness);
}

#[test]
fn beside_the_map_the_whole_scroll_bar_scrolls_the_list_and_the_map_keeps_its_width() {
    let dir = drive();
    let names: Vec<String> =
        (0..80_u32).map(|number| format!("aaa/file-{number:02}.txt")).collect();
    sized(
        &dir.path().join("data"),
        &names.iter().map(|name| (name.as_str(), 1)).collect::<Vec<_>>(),
    );
    let mut harness = with_map(dir.path(), |_| {});
    let width = saved(dir.path()).map().width();
    assert!(visible(&harness, "aaa"), "the top of the list");
    let bar = scroll_bar(&harness);
    let edge = Align2::RIGHT_TOP.anchor_size(bar.right_top(), vec2(1.0, 1.0)).center();
    drag(
        &mut harness,
        edge,
        Align2::RIGHT_BOTTOM.anchor_size(bar.right_bottom(), vec2(1.0, 1.0)).center(),
    );
    assert!(!visible(&harness, "aaa"), "dragging the bar's outer edge scrolled the list");
    assert_eq!(
        saved(dir.path()).map().width().to_bits(),
        width.to_bits(),
        "and did not resize the map"
    );
}

#[test]
fn hovering_a_tile_tells_its_path_size_and_entries() {
    let dir = drive();
    let folders: Vec<String> =
        (0..30_u32).map(|number| format!("many-{number:02}/f.txt")).collect();
    sized(
        &dir.path().join("data"),
        &folders.iter().map(|name| (name.as_str(), 1024)).collect::<Vec<_>>(),
    );
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Tiles(11)));
    let data = dir.path().join("data");
    let tips = [
        (
            "a.bin, 40.0 KB",
            format!("{}\n40.0 KB in 1 entry", data.join("big").join("a.bin").display()),
        ),
        ("Other, 30.1 KB", format!("Other entries in {}\n30.1 KB in 62 entries", data.display())),
    ];
    for (tile_label, tip) in tips {
        hover_for_tip(&mut harness, tile_label);
        assert!(harness.query_by_label(&tip).is_some(), "{tip}");
    }
}

#[test]
fn files_are_painted_paler_than_the_folders_beside_them() {
    let dir = drive();
    let harness = with_map(dir.path(), |_| {});
    let surface = harness.ctx.global_style().visuals.panel_fill;
    let distance = |label: &str| {
        let rect = harness.get_by_role_and_label(Role::Button, label).rect();
        let fill = harness
            .output()
            .shapes
            .iter()
            .find_map(|clipped| {
                let Shape::Rect(painted) = &clipped.shape else { return None };
                (painted.rect == rect).then_some(painted.fill)
            })
            .expect("painted");
        [(fill.r(), surface.r()), (fill.g(), surface.g()), (fill.b(), surface.b())]
            .map(|(own, back)| u32::from(own.abs_diff(back)))
            .iter()
            .sum::<u32>()
    };
    assert!(
        distance("a.bin, 40.0 KB") < distance("inner, 10.0 KB"),
        "a.bin lies beside inner in big"
    );
}

// The text painted on a tile's first and second line.
fn label_lines(harness: &Harness<'_, EverythingApp>, label: &str) -> Vec<String> {
    let first = harness.get_by_role_and_label(Role::Button, label).rect().shrink2(vec2(3.0, 1.0));
    let second = first.translate(vec2(0.0, 14.0));
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            let Shape::Text(text) = &clipped.shape else { return None };
            [first.left_top(), second.left_top()]
                .contains(&text.pos)
                .then(|| text.galley.text().to_owned())
        })
        .collect()
}

#[test]
fn tiles_are_labelled_as_far_as_they_have_room() {
    let dir = drive();
    let harness = with_map(dir.path(), |_| {});
    let lines = |label: &str| label_lines(&harness, label);
    assert_eq!(lines("big, 70.0 KB"), ["big  70.0 KB"], "a folder showing what it holds: one line");
    assert_eq!(lines("a.bin, 40.0 KB"), ["a.bin", "40.0 KB"], "room for name and size");
    assert_eq!(lines("tiny, 100 B"), Vec::<String>::new(), "too narrow for a name");
    assert_eq!(lines("d.txt, 4.00 KB"), Vec::<String>::new(), "too short for a name");
}

#[test]
fn a_file_tile_with_room_for_one_line_shows_its_name_only() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let data = dir.path().join("data");
    sized(&data, &[("main.bin", 200 * 1024), ("thin.bin", 10 * 1024)]);
    prepare(dir.path(), &[&data]);
    let harness = with_map(dir.path(), |_| {});
    assert_eq!(label_lines(&harness, "thin.bin, 10.0 KB"), ["thin.bin"], "its size shows on hover");
}

#[test]
fn the_rest_of_several_indexed_folders_tells_what_it_holds_and_leads_nowhere() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let names: Vec<String> = (0..12_u32).map(|number| format!("root-{number:02}/f.bin")).collect();
    let files: Vec<(&str, u64)> = names.iter().map(|name| (name.as_str(), 1024)).collect();
    sized(dir.path(), &files);
    let roots: Vec<PathBuf> =
        (0..12_u32).map(|number| dir.path().join(format!("root-{number:02}"))).collect();
    prepare(dir.path(), &roots.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    let mut harness = with_map(dir.path(), |layout| layout.map_mut().change(MapChange::Tiles(10)));
    let rest = "Other, 3.00 KB";
    hover_for_tip(&mut harness, rest);
    assert!(harness.query_by_label("Other entries\n3.00 KB in 6 entries").is_some());
    click(&mut harness, rest);
    let app = harness.state_mut();
    let (_, rows, selection) = app.controller.results_mut().view();
    assert!(selection.ordered(rows).is_empty(), "the rest of the top has no row to lead to");
}

// The outlines drawn two points wide: the one of the tile under the pointer.
fn hover_outlines(harness: &Harness<'_, EverythingApp>) -> Vec<Rect> {
    let shapes = harness.output().shapes.iter().map(|clipped| &clipped.shape);
    let rects =
        shapes.filter_map(|shape| if let Shape::Rect(rect) = shape { Some(rect) } else { None });
    rects.filter(|rect| rect.stroke.width.total_cmp(&2.0).is_eq()).map(|rect| rect.rect).collect()
}

#[test]
fn the_tile_under_the_pointer_and_only_it_gets_a_stronger_outline() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    assert_eq!(hover_outlines(&harness), Vec::<Rect>::new());
    let file = harness.get_by_role_and_label(Role::Button, "c.bin, 10.0 KB");
    let place = file.rect();
    file.hover();
    harness.step();
    assert_eq!(hover_outlines(&harness), [place], "c.bin, not inner that holds it");
}

// Whether the button of the label is drawn with an outline: a framed rectangle around it.
fn outlined(harness: &Harness<'_, EverythingApp>, label: &str) -> bool {
    let button = harness.get_by_role_and_label(Role::Button, label).rect();
    harness.output().shapes.iter().any(|clipped| {
        let Shape::Rect(drawn) = &clipped.shape else { return false };
        !drawn.stroke.is_empty()
            && drawn.rect.expand(1.0).contains_rect(button.shrink(1.0))
            && button.expand(1.0).contains_rect(drawn.rect)
    })
}

#[test]
fn the_measure_not_chosen_is_outlined_like_the_size_map_button() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    assert!(outlined(&harness, "Count"), "Count while Size is chosen");
    harness.get_by_label("Count").click();
    settle(&mut harness);
    assert!(outlined(&harness, "Size"), "Size while Count is chosen");
}

#[test]
fn the_tiles_holding_the_one_under_the_pointer_are_outlined_too() {
    let dir = drive();
    let mut harness = with_map(dir.path(), |_| {});
    let tile = |shown: &Harness<'_, EverythingApp>, name: &str| {
        let prefix = format!("{name}, ");
        shown
            .query_all_by_role(Role::Button)
            .find(|node| node.accesskit_node().label().unwrap_or_default().starts_with(&prefix))
            .map(|node| node.rect())
            .expect("a tile")
    };
    let (inner, big) = (tile(&harness, "inner"), tile(&harness, "big"));
    let file = harness.get_by_role_and_label(Role::Button, "c.bin, 10.0 KB");
    let place = file.rect();
    file.hover();
    harness.step();
    let shapes = harness.output().shapes.iter().map(|clipped| &clipped.shape);
    let rects =
        shapes.filter_map(|shape| if let Shape::Rect(rect) = shape { Some(rect) } else { None });
    let lineage: Vec<Rect> = rects
        .filter(|rect| rect.stroke.width.total_cmp(&1.5).is_eq())
        .map(|rect| rect.rect)
        .collect();
    assert!(lineage.contains(&inner) && lineage.contains(&big), "{lineage:?}");
    assert!(lineage.iter().all(|held| held.contains_rect(place)), "only tiles that hold c.bin");
}
