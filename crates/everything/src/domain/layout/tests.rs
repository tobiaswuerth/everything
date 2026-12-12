use super::{Layout, LayoutFile, ListLayout, MAX_TILES, MapChange, MapLayout};
use crate::domain::columns::MAX_WIDTH;
use crate::domain::footprint::Measure;

#[test]
fn the_map_is_hidden_by_default_and_weighs_by_size() {
    let map = Layout::default().map().clone();
    assert_eq!((map.shown(), map.width(), map.tiles()), (false, 360.0, 300));
    assert_eq!(map.measure(), Measure::Bytes);
}

#[test]
fn map_choices_are_kept_within_bounds() {
    let mut layout = Layout::default();
    let map = layout.map_mut();
    for (asked, tiles) in [(0, 10), (60_000, MAX_TILES), (500, 500)] {
        map.change(MapChange::Tiles(asked));
        assert_eq!(map.tiles(), tiles);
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
    let map = MapLayout { measure: Measure::Entries, shown: true, tiles: 1, width: -5.0 };
    let list = ListLayout { fit_columns: true, scroll_map_width: 1e9 };
    let layout = Layout::from(LayoutFile { fit_columns: None, list, map, ..LayoutFile::default() });
    assert!(layout.list().fit_columns(), "kept");
    assert!(layout.list().scroll_map_width().total_cmp(&400.0).is_eq(), "the scroll map clamped");
    let read = layout.map();
    assert_eq!((read.tiles(), read.width()), (10, 160.0));
    assert_eq!((read.measure(), read.shown()), (Measure::Entries, true));
}

#[test]
fn whether_columns_fit_the_window_is_off_until_chosen() {
    let mut layout = Layout::default();
    assert!(!layout.list().fit_columns());
    layout.list_mut().set_fit_columns(true);
    assert!(layout.list().fit_columns());
}

#[test]
fn the_scroll_map_starts_96_points_wide_and_keeps_within_its_bounds() {
    let mut list = ListLayout::default();
    assert!(list.scroll_map_width().total_cmp(&96.0).is_eq());
    let widths = [30.0, 120.4, 1e9, f32::NAN, -5.0].map(|width| {
        list.set_scroll_map_width(width);
        list.scroll_map_width()
    });
    assert_eq!(widths, [60.0, 120.0, 400.0, 96.0, 60.0], "NaN as at first");
}
