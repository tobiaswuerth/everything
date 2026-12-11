use alloc::sync::Arc;
use core::iter;
use std::collections::HashSet;

use super::{Item, Placed, View, inner, plan};
use crate::domain::footprint::{Footprint, Measure};
use crate::domain::index::{EntryId, Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::domain::treemap::Tile;
use crate::test_support::index_of;

const AREA: Tile = Tile::new(0, 0, 400, 200);

// D: 0, a 1, x 2, y 3, b 4, deep 5, z 6, E: 7, w 8.
fn drives() -> Snapshot {
    snapshot(&[
        ("D:", Meta::dir(0)),
        ("D:\\a", Meta::dir(0)),
        ("D:\\a\\x.txt", Meta::file(100, 0)),
        ("D:\\a\\y.txt", Meta::file(50, 0)),
        ("D:\\b", Meta::dir(0)),
        ("D:\\b\\deep", Meta::dir(0)),
        ("D:\\b\\deep\\z.bin", Meta::file(1000, 0)),
        ("E:", Meta::dir(0)),
        ("E:\\w.txt", Meta::file(7, 0)),
    ])
}

fn snapshot(entries: &[(&str, Meta)]) -> Snapshot {
    Snapshot::new(Arc::new(Catalog::new(index_of(entries))), NAMES_BUDGET)
}

const fn id(raw: u32) -> EntryId {
    EntryId::from_raw(raw)
}

fn files() -> Vec<EntryId> {
    [2, 3, 6, 8].map(id).to_vec()
}

fn placed(drilled: &HashSet<EntryId>, measure: Measure, cap: usize) -> Vec<Placed> {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &files());
    plan(&snapshot, &footprint, &View::new(measure, cap, drilled), AREA)
}

// How deep a tile lies: in how many tiles of folders that show what they hold.
fn depth(found: &[Placed], tile: Placed) -> usize {
    let within = |outer: Tile, inner: Tile| {
        let right = |place: Tile| place.left().saturating_add(place.width());
        let bottom = |place: Tile| place.top().saturating_add(place.height());
        inner.left() >= outer.left()
            && inner.top() >= outer.top()
            && right(inner) <= right(outer)
            && bottom(inner) <= bottom(outer)
    };
    let holding = found.iter().filter(|other| other.holds() && **other != tile);
    holding.filter(|other| within(other.tile(), tile.tile())).count()
}

fn items(found: &[Placed]) -> Vec<(Item, usize)> {
    found.iter().map(|&tile| (tile.item(), depth(found, tile))).collect()
}

fn entry(found: &[Placed], raw: u32) -> Placed {
    *found.iter().find(|tile| tile.item() == Item::Entry(id(raw))).expect("shown")
}

#[test]
fn the_fewest_tiles_show_the_indexed_folders_heaviest_first_filling_the_area() {
    let found = placed(&HashSet::new(), Measure::Bytes, 2);
    let expected = [(Item::Entry(id(0)), 0), (Item::Rest(None), 0)];
    assert_eq!(items(&found), expected, "E: is far below an even share of two tiles");
    let area: u64 = found.iter().map(|tile| tile.tile().area()).sum();
    assert_eq!(area, AREA.area());
    assert!(found[0].openable(), "D: holds more and has room to show it");
    assert!(!found[0].holds(), "no tile is left to show what it holds");
    assert_eq!(found[0].weight().bytes(), 1150);
    let many = placed(&HashSet::new(), Measure::Bytes, 100);
    assert!(!entry(&many, 7).openable(), "E: is too narrow to show anything inside");
}

#[test]
fn each_further_tile_opens_the_largest_folder_shown_whatever_its_depth() {
    let found = placed(&HashSet::new(), Measure::Bytes, 5);
    let expected = [
        (Item::Entry(id(0)), 0),
        (Item::Rest(None), 0),
        (Item::Entry(id(4)), 1),
        (Item::Entry(id(1)), 1),
        (Item::Entry(id(5)), 2),
    ];
    assert_eq!(items(&found), expected, "b, the larger, opens before a");
    assert!(entry(&found, 0).holds() && entry(&found, 4).holds());
    assert!(!entry(&found, 1).holds() && entry(&found, 1).openable(), "a waits for a tile more");
    let drive = entry(&found, 0).tile();
    for raw in [1, 4, 5] {
        let inside = entry(&found, raw).tile();
        assert!(inside.left() >= drive.left() && inside.top() > drive.top(), "{inside:?}");
        let (right, edge) = (
            inside.left().saturating_add(inside.width()),
            drive.left().saturating_add(drive.width()),
        );
        assert!(right <= edge, "{inside:?} in {drive:?}");
    }
}

#[test]
fn a_folder_opens_only_where_some_of_its_own_entries_show_and_the_count_caps_the_tiles() {
    let three = placed(&HashSet::new(), Measure::Bytes, 3);
    let only = [(Item::Entry(id(0)), 0), (Item::Rest(None), 0)];
    assert_eq!(items(&three), only, "one tile left would show D: as Other only");
    for cap in 1..=12 {
        assert!(placed(&HashSet::new(), Measure::Bytes, cap).len() <= cap, "{cap}");
    }
}

#[test]
fn a_folder_shown_inside_and_the_folders_toward_it_open_before_larger_ones() {
    let drilled: HashSet<EntryId> = iter::once(id(1)).collect();
    let found = placed(&drilled, Measure::Bytes, 6);
    assert!(entry(&found, 1).holds(), "a opens though b is larger");
    assert!(!entry(&found, 4).holds());
    assert_eq!(depth(&found, entry(&found, 2)), 2, "x.txt shows inside a");
}

#[test]
fn a_folder_shown_inside_opens_on_tiles_of_its_own_when_the_count_is_spent() {
    let drilled: HashSet<EntryId> = iter::once(id(0)).collect();
    let found = placed(&drilled, Measure::Bytes, 2);
    let expected = [
        (Item::Entry(id(0)), 0),
        (Item::Rest(None), 0),
        (Item::Entry(id(4)), 1),
        (Item::Entry(id(1)), 1),
    ];
    assert_eq!(items(&found), expected, "two tiles for D: beyond the two of the overview");
    let undrilled = placed(&HashSet::new(), Measure::Bytes, 2);
    assert_eq!(undrilled.len(), 2);
}

#[test]
fn counting_weighs_by_entries() {
    let counted = placed(&HashSet::new(), Measure::Entries, 2);
    assert_eq!(counted[0].weight().entries(), 3, "D: holds three listed files");
    assert_eq!(counted[1].weight().entries(), 1);
}

#[test]
fn items_too_small_to_see_merge_into_the_rest_of_their_folder() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &files());
    let none = HashSet::new();
    let tiny = Tile::new(0, 0, 12, 10);
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 100, &none), tiny);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0), (Item::Rest(None), 0)], "E: is too small");
    assert_eq!(found[1].weight().bytes(), 7);
}

#[test]
fn a_single_indexed_folder_is_not_one_tile_the_map_starts_inside_it() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(2), id(3), id(6)]);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 2, &none), AREA);
    assert_eq!(items(&found), [(Item::Entry(id(4)), 0), (Item::Entry(id(1)), 0)], "b and a in D:");
}

#[test]
fn the_rest_of_a_folder_is_what_lies_inside_it_apart_from_its_tiles_not_the_folder_itself() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(0), id(1), id(2), id(3)]);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Entries, 100, &none), AREA);
    let expected = [(Item::Entry(id(1)), 0), (Item::Entry(id(2)), 1), (Item::Entry(id(3)), 1)];
    assert_eq!(items(&found), expected, "no Other tile for D: or a themselves");
}

#[test]
fn a_count_one_short_of_every_tile_makes_room_for_the_rest() {
    let snapshot = snapshot(&[
        ("D:", Meta::dir(0)),
        ("D:\\d.bin", Meta::file(300, 0)),
        ("E:", Meta::dir(0)),
        ("E:\\e.bin", Meta::file(200, 0)),
        ("F:", Meta::dir(0)),
        ("F:\\f.bin", Meta::file(100, 0)),
    ]);
    let footprint = Footprint::of(&snapshot, &[id(1), id(3), id(5)]);
    let none = HashSet::new();
    let fits = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 3, &none), AREA);
    assert_eq!(fits.len(), 3, "no Other tile");
    let short = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 2, &none), AREA);
    assert_eq!(items(&short), [(Item::Entry(id(0)), 0), (Item::Rest(None), 0)]);
    assert_eq!(short[1].weight().bytes(), 300, "E: and F: together");
}

#[test]
fn a_folder_shows_its_contents_only_inside_a_strip_wide_and_tall_enough() {
    assert_eq!(inner(Tile::new(10, 20, 12, 28)), Some(Tile::new(12, 38, 8, 8)), "the smallest");
    for (width, height) in [(11, 28), (12, 27), (400, 27), (11, 400), (3, 400), (400, 10)] {
        assert_eq!(inner(Tile::new(0, 0, width, height)), None, "{width} by {height}");
    }
}

#[test]
fn a_listed_folder_with_nothing_listed_inside_cannot_be_shown_inside() {
    let snapshot = drives();
    let none = HashSet::new();
    let view = View::new(Measure::Entries, 100, &none);
    let empty = plan(&snapshot, &Footprint::of(&snapshot, &[id(1)]), &view, AREA);
    assert_eq!(items(&empty), [(Item::Entry(id(1)), 0)]);
    assert!(!empty[0].openable(), "a holds nothing listed");
}

#[test]
fn a_single_file_listed_at_the_top_is_its_own_tile() {
    let snapshot = snapshot(&[("top.bin", Meta::file(5, 0)), ("D:", Meta::dir(0))]);
    let footprint = Footprint::of(&snapshot, &[id(0)]);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 100, &none), AREA);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0)], "not the rest of a file");
}

#[test]
fn a_single_indexed_folder_listed_alone_is_shown_itself() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(0)]);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Entries, 100, &none), AREA);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0)], "D: holds nothing listed to start in");
}

#[test]
fn hues_go_to_regions_of_even_area_whatever_their_depth_largest_first() {
    let found = placed(&HashSet::new(), Measure::Bytes, 100);
    let group = |raw: u32| entry(&found, raw).group();
    assert_eq!(group(4), Some(0), "b, the largest region");
    assert_eq!((group(5), group(6)), (Some(0), Some(0)), "deep and z lie in b");
    assert_eq!((group(2), group(3), group(7)), (Some(1), Some(2), Some(3)), "x, y and E:");
    assert_eq!((group(0), group(1)), (None, None), "D: and a are split into regions");
}

#[test]
fn a_region_with_more_entries_than_hues_gives_its_largest_a_hue_each_and_the_rest_none() {
    let mut entries = vec![("P:", Meta::dir(0))];
    let names: Vec<String> = (0..9_u8).map(|number| format!("P:\\{number}.bin")).collect();
    entries.extend(names.iter().map(|name| (name.as_str(), Meta::file(100, 0))));
    entries.extend([("Q:", Meta::dir(0)), ("Q:\\q.bin", Meta::file(10, 0))]);
    let snapshot = snapshot(&entries);
    let listed: Vec<EntryId> = (1..=9).chain(iter::once(11)).map(id).collect();
    let footprint = Footprint::of(&snapshot, &listed);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 100, &none), AREA);
    let inside: Vec<Placed> =
        found.iter().copied().filter(|&tile| depth(&found, tile) == 1).collect();
    assert_eq!(inside.len(), 9);
    let mut hues: Vec<usize> = inside.iter().filter_map(|tile| tile.group()).collect();
    hues.sort_unstable();
    assert_eq!(hues, (0..8).collect::<Vec<_>>(), "eight of the nine, each its own: {inside:?}");
}

#[test]
fn the_folders_of_the_largest_drive_take_the_hues_before_a_small_drive_does() {
    let mut entries = vec![("C:", Meta::dir(0))];
    let small: Vec<String> = (0..3_u8).map(|number| format!("C:\\{number}.bin")).collect();
    entries.extend(small.iter().map(|name| (name.as_str(), Meta::file(10, 0))));
    entries.push(("D:", Meta::dir(0)));
    let large: Vec<String> = (0..12_u8).map(|number| format!("D:\\{number}.bin")).collect();
    entries.extend(large.iter().map(|name| (name.as_str(), Meta::file(100, 0))));
    let snapshot = snapshot(&entries);
    let listed: Vec<EntryId> = (1..=3).chain(5..=16).map(id).collect();
    let footprint = Footprint::of(&snapshot, &listed);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 100, &none), AREA);
    let hue_of = |raw: u32| {
        found.iter().find(|tile| tile.item() == Item::Entry(id(raw))).and_then(|tile| tile.group())
    };
    let on_d = (5..=16).filter(|&raw| hue_of(raw).is_some()).count();
    assert_eq!(on_d, 8, "D:'s folders take every hue");
    assert!((1..=3).all(|raw| hue_of(raw).is_none()), "C:'s files none");
}

#[test]
fn an_item_far_below_an_even_share_merges_into_the_rest_so_tiles_go_to_the_largest() {
    let mut entries = vec![("P:", Meta::dir(0)), ("P:\\big.bin", Meta::file(1000, 0))];
    let names: Vec<String> = (0..30_u8).map(|number| format!("P:\\{number}.bin")).collect();
    entries.extend(names.iter().map(|name| (name.as_str(), Meta::file(1, 0))));
    entries.extend([("Q:", Meta::dir(0)), ("Q:\\q.bin", Meta::file(500, 0))]);
    let snapshot = snapshot(&entries);
    let listed: Vec<EntryId> = (1..=31).chain(iter::once(33)).map(id).collect();
    let footprint = Footprint::of(&snapshot, &listed);
    let none = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 10, &none), AREA);
    let inside: Vec<Item> =
        found.iter().filter(|&&tile| depth(&found, tile) == 1).map(|tile| tile.item()).collect();
    assert_eq!(inside[0], Item::Entry(id(1)), "big.bin");
    assert!(inside.contains(&Item::Rest(Some(id(0)))), "the thirty small files in one tile");
    assert!(found.len() <= 10);
}
