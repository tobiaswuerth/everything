use super::{ColumnLayout, Columns, MAX_WIDTH, MIN_WIDTH, Side};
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
    layout.toggle(Column::Path);
    assert_eq!(visible(&layout), [Column::Name, Column::Size, Column::Modified]);
    assert!(!layout.is_visible(Column::Path));
    for column in [Column::Name, Column::Size] {
        layout.toggle(column);
    }
    assert_eq!(visible(&layout), [Column::Modified]);
    assert!(!layout.can_hide(Column::Modified));
    layout.toggle(Column::Modified);
    assert_eq!(visible(&layout), [Column::Modified], "the last column stays");
    layout.toggle(Column::Path);
    assert_eq!(visible(&layout), [Column::Path, Column::Modified]);
}

#[test]
fn columns_move_past_their_visible_neighbours() {
    let mut layout = Columns::default();
    layout.shift(Column::Size, Side::Left);
    assert_eq!(visible(&layout), [Column::Name, Column::Size, Column::Path, Column::Modified]);
    layout.toggle(Column::Path);
    layout.shift(Column::Size, Side::Right);
    assert_eq!(visible(&layout), [Column::Name, Column::Modified, Column::Size]);
    assert!(!layout.can_shift(Column::Size, Side::Right));
    assert!(!layout.can_shift(Column::Name, Side::Left));
    layout.shift(Column::Name, Side::Left);
    assert_eq!(visible(&layout), [Column::Name, Column::Modified, Column::Size]);
    layout.toggle(Column::Path);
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
            .map(|&(column, visible, width)| ColumnLayout { column, visible, width })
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
    assert!(layout.fit(405), "260 + 330 + 90 + 130 halved");
    assert_eq!(widths(&layout), [130.0, 165.0, 45.0, 65.0]);
    assert!(!layout.fit(405), "already fitted");
    layout.toggle(Column::Type);
    assert_eq!(widths(&layout), [130.0, 165.0, 45.0, 65.0, 80.0], "a hidden column kept its width");
    assert!(layout.fit(0), "too narrow");
    assert_eq!(widths(&layout), [MIN_WIDTH; 5], "the columns at their least, cut off");
}
