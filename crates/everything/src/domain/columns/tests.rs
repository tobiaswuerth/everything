use super::{ColumnLayout, Columns, MAX_WIDTH, MIN_WIDTH, Mark, Side, fit_content};
use crate::domain::order::Column;

fn width(layout: &Columns, column: Column) -> f32 {
    layout.columns.iter().find(|entry| entry.column == column).map_or(f32::NAN, |entry| entry.width)
}

fn visible(layout: &Columns) -> Vec<Column> {
    layout.visible().map(|(column, _)| column).collect()
}

#[test]
fn the_classic_columns_are_shown_by_default_and_the_dates_made_and_types_are_not() {
    let layout = Columns::default();
    assert_eq!(visible(&layout), [Column::Name, Column::Path, Column::Size, Column::Modified]);
    assert!(layout.visible().all(|(_, width)| width >= MIN_WIDTH));
}

#[test]
fn columns_can_be_hidden_and_shown_again_but_never_all_hidden() {
    let mut layout = Columns::default();
    layout.toggle(Column::Path, Mark::Shown);
    assert_eq!(visible(&layout), [Column::Name, Column::Size, Column::Modified]);
    assert!(!layout.is(Column::Path, Mark::Shown));
    for column in [Column::Name, Column::Size] {
        layout.toggle(column, Mark::Shown);
    }
    assert_eq!(visible(&layout), [Column::Modified]);
    assert!(!layout.can_hide(Column::Modified));
    layout.toggle(Column::Modified, Mark::Shown);
    assert_eq!(visible(&layout), [Column::Modified], "the last column stays");
    layout.toggle(Column::Path, Mark::Shown);
    assert_eq!(visible(&layout), [Column::Path, Column::Modified]);
}

#[test]
fn columns_move_past_their_visible_neighbours() {
    let mut layout = Columns::default();
    layout.shift(Column::Size, Side::Left);
    assert_eq!(visible(&layout), [Column::Name, Column::Size, Column::Path, Column::Modified]);
    layout.toggle(Column::Path, Mark::Shown);
    layout.shift(Column::Size, Side::Right);
    assert_eq!(visible(&layout), [Column::Name, Column::Modified, Column::Size]);
    assert!(!layout.can_shift(Column::Size, Side::Right));
    assert!(!layout.can_shift(Column::Name, Side::Left));
    layout.shift(Column::Name, Side::Left);
    assert_eq!(visible(&layout), [Column::Name, Column::Modified, Column::Size]);
    layout.toggle(Column::Path, Mark::Shown);
    assert_eq!(visible(&layout), [Column::Name, Column::Modified, Column::Path, Column::Size]);
}

#[test]
fn widths_are_kept_within_bounds() {
    let mut layout = Columns::default();
    layout.set_width(Column::Size, 123.0);
    layout.set_width(Column::Name, 1.0);
    layout.set_width(Column::Path, f32::INFINITY);
    layout.set_width(Column::Modified, f32::NAN);
    let widths: Vec<f32> = layout.visible().map(|(_, width)| width).collect();
    assert_eq!(widths, [MIN_WIDTH, MAX_WIDTH, 123.0, width(&Columns::default(), Column::Modified)]);
}

fn raw(entries: &[(Column, bool, f32)]) -> Columns {
    Columns {
        columns: entries
            .iter()
            .map(|&(column, visible, width)| ColumnLayout { column, locked: None, visible, width })
            .collect(),
    }
}

#[test]
fn a_layout_read_from_disk_is_repaired_to_hold_every_column_once() {
    let layout =
        raw(&[(Column::Size, false, 77.0), (Column::Size, true, 99.0), (Column::Name, false, 5.0)])
            .normalized();
    assert_eq!(visible(&layout), [Column::Path, Column::Modified]);
    assert_eq!(
        Vec::from([width(&layout, Column::Size), width(&layout, Column::Name)]),
        [77.0, MIN_WIDTH]
    );
    let all_hidden = raw(&Column::ALL.map(|column| (column, false, 90.0))).normalized();
    assert_eq!(visible(&all_hidden), [Column::Name]);
    assert_eq!(raw(&[]).normalized(), Columns::default());
}

fn widths(layout: &Columns) -> Vec<f32> {
    layout.visible().map(|(_, width)| width).collect()
}

#[test]
fn fitting_spreads_the_room_over_the_shown_columns_only() {
    let mut layout = Columns::default();
    for (column, width) in [(Column::Size, 90.0), (Column::Modified, 130.0)] {
        layout.toggle(column, Mark::Locked);
        layout.set_width(column, width);
    }
    assert!(layout.fit(405), "260 + 330 + 90 + 130 halved");
    assert_eq!(widths(&layout), [130.0, 165.0, 45.0, 65.0]);
    assert!(!layout.fit(405), "already fitted");
    layout.toggle(Column::Type, Mark::Shown);
    assert_eq!(widths(&layout), [130.0, 165.0, 45.0, 65.0, 80.0], "a hidden column kept its width");
    assert!(layout.fit(0), "too narrow");
    assert_eq!(widths(&layout), [MIN_WIDTH; 5], "the columns at their least, cut off");
}

#[test]
fn size_and_the_dates_are_locked_by_default_and_a_lock_can_be_lifted() {
    let mut layout = Columns::default();
    let locked = |columns: &Columns| -> Vec<Column> {
        Column::ALL.into_iter().filter(|&column| columns.is(column, Mark::Locked)).collect()
    };
    let by_default = [Column::Size, Column::Modified, Column::Created, Column::Status];
    assert_eq!(locked(&layout), by_default);
    layout.toggle(Column::Size, Mark::Locked);
    layout.toggle(Column::Name, Mark::Locked);
    assert_eq!(locked(&layout), [Column::Name, Column::Modified, Column::Created, Column::Status]);
}

#[test]
fn fitting_leaves_locked_columns_as_they_are_and_spreads_the_room_over_the_rest() {
    let mut layout = Columns::default();
    let (size, modified) = (width(&layout, Column::Size), width(&layout, Column::Modified));
    assert!(layout.fit(1000));
    assert_eq!((width(&layout, Column::Size), width(&layout, Column::Modified)), (size, modified));
    let free = width(&layout, Column::Name) + width(&layout, Column::Path);
    assert!((free + size + modified - 1000.0).abs() <= 1.0, "the rest filled: {free}");
    for column in [Column::Name, Column::Path] {
        layout.toggle(column, Mark::Locked);
    }
    assert!(!layout.fit(400), "all shown columns locked: nothing to fit");
}

// Name, Path, Size and Date Modified at their widths, as the default columns show them.
fn shown(layout: &Columns) -> Vec<f32> {
    layout.visible().map(|(_, width)| width).collect()
}

#[test]
fn a_column_fitted_to_its_content_takes_room_to_spare_and_leaves_the_others() {
    let mut layout = Columns::default();
    assert_eq!(shown(&layout), [260.0, 330.0, 60.0, 104.0]);
    fit_content(&mut layout, Column::Name, 300, (1000, false));
    assert_eq!(shown(&layout), [300.0, 330.0, 60.0, 104.0]);
    fit_content(&mut layout, Column::Name, 100, (1000, false));
    assert_eq!(shown(&layout), [100.0, 330.0, 60.0, 104.0], "narrowed, the others kept");
}

#[test]
fn a_column_fitted_past_the_room_narrows_the_other_unlocked_ones_as_far_as_their_least() {
    let mut layout = Columns::default();
    fit_content(&mut layout, Column::Name, 400, (754, false));
    assert_eq!(shown(&layout), [400.0, 190.0, 60.0, 104.0], "Path gave way, the locked kept");
    fit_content(&mut layout, Column::Name, 2000, (754, false));
    assert_eq!(shown(&layout), [550.0, 40.0, 60.0, 104.0], "no further than Path's least");
    let mut overflowing = Columns::default();
    fit_content(&mut overflowing, Column::Name, 300, (500, false));
    assert_eq!(shown(&overflowing), [300.0, 290.0, 60.0, 104.0], "no further past the room");
}

#[test]
fn columns_that_fill_the_room_share_what_a_column_fitted_to_its_content_leaves() {
    let mut layout = Columns::default();
    fit_content(&mut layout, Column::Name, 100, (754, true));
    assert_eq!(shown(&layout), [100.0, 490.0, 60.0, 104.0]);
    fit_content(&mut layout, Column::Size, 90, (754, true));
    assert_eq!(shown(&layout).iter().sum::<f32>(), 754.0, "{:?}", shown(&layout));
    assert!(width(&layout, Column::Size).total_cmp(&90.0).is_eq(), "locked, and fitted as asked");
}

#[test]
fn a_hidden_column_is_not_fitted_to_its_content() {
    let mut layout = Columns::default();
    fit_content(&mut layout, Column::Type, 300, (754, true));
    assert_eq!(layout, Columns::default());
}
