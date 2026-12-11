use super::{
    ColumnLayout, Columns, Layout, MAX_BOXES, MAX_LEVELS, MAX_WIDTH, MIN_WIDTH, MapChange,
    MapLayout, Side,
};
use crate::domain::footprint::Measure;
use crate::domain::order::Column;

fn width(layout: &Columns, column: Column) -> f32 {
    layout.columns.iter().find(|entry| entry.column == column).map_or(f32::NAN, |entry| entry.width)
}

fn visible(layout: &Columns) -> Vec<Column> {
    layout.visible().map(|(column, _)| column).collect()
}

#[test]
fn every_column_is_shown_by_default_in_the_classic_order() {
    let layout = Columns::default();
    assert_eq!(visible(&layout), Column::ALL);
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

#[test]
fn the_table_identity_changes_with_the_visible_columns_only() {
    let mut layout = Columns::default();
    let before = layout.signature();
    layout.set_width(Column::Name, 300.0);
    assert_eq!(layout.signature(), before);
    layout.toggle(Column::Size);
    assert_ne!(layout.signature(), before);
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

#[test]
fn the_map_is_hidden_by_default_and_weighs_by_size() {
    let map = Layout::default().map().clone();
    assert_eq!((map.shown(), map.width(), map.levels(), map.boxes()), (false, 360.0, 3, 300));
    assert_eq!(map.measure(), Measure::Bytes);
}

#[test]
fn map_choices_are_kept_within_bounds() {
    let mut layout = Layout::default();
    let map = layout.map_mut();
    let changes = [
        (MapChange::Levels(0), 1),
        (MapChange::Levels(200), MAX_LEVELS),
        (MapChange::Levels(5), 5),
    ];
    for (change, levels) in changes {
        map.change(change);
        assert_eq!(map.levels(), levels);
    }
    for (asked, boxes) in [(0, 10), (60_000, MAX_BOXES), (500, 500)] {
        map.change(MapChange::Boxes(asked));
        assert_eq!(map.boxes(), boxes);
    }
    for (asked, width) in [(f32::NAN, 360.0), (10.0, 160.0), (1e9, MAX_WIDTH), (400.4, 400.0)] {
        map.change(MapChange::Width(asked));
        assert_eq!(map.width().to_bits(), width.to_bits(), "{asked}");
    }
    map.change(MapChange::Measure(Measure::Entries));
    map.change(MapChange::Shown(true));
    assert_eq!((map.measure(), map.shown()), (Measure::Entries, true));
}

#[test]
fn a_map_read_from_disk_is_kept_within_bounds() {
    let map =
        MapLayout { boxes: 1, levels: 99, measure: Measure::Entries, shown: true, width: -5.0 };
    let layout = Layout { columns: Columns::default(), map, ..Layout::default() }.normalized();
    let read = layout.map();
    assert_eq!((read.boxes(), read.levels(), read.width()), (10, MAX_LEVELS, 160.0));
    assert_eq!((read.measure(), read.shown()), (Measure::Entries, true));
}
