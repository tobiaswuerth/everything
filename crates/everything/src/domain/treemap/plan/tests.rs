use alloc::sync::Arc;
use core::iter;
use std::collections::HashSet;

use super::{Item, Placed, View, inner, plan};
use crate::domain::footprint::Footprint;
use crate::domain::footprint::Measure;
use crate::domain::index::{EntryId, Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::domain::treemap::Tile;
use crate::test_support::index_of;

const AREA: Tile = Tile::new(0, 0, 400, 200);

// D: 0, a 1, x 2, y 3, b 4, deep 5, z 6, E: 7, w 8.
fn drives() -> Snapshot {
    let index = index_of(&[
        ("D:", Meta::dir(0)),
        ("D:\\a", Meta::dir(0)),
        ("D:\\a\\x.txt", Meta::file(100, 0)),
        ("D:\\a\\y.txt", Meta::file(50, 0)),
        ("D:\\b", Meta::dir(0)),
        ("D:\\b\\deep", Meta::dir(0)),
        ("D:\\b\\deep\\z.bin", Meta::file(1000, 0)),
        ("E:", Meta::dir(0)),
        ("E:\\w.txt", Meta::file(7, 0)),
    ]);
    Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET)
}

const fn id(raw: u32) -> EntryId {
    EntryId::from_raw(raw)
}

fn files() -> Vec<EntryId> {
    [2, 3, 6, 8].map(id).to_vec()
}

fn placed(depth: u8, opened: &HashSet<EntryId>, measure: Measure, cap: usize) -> Vec<Placed> {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &files());
    plan(&snapshot, &footprint, &View::new(measure, depth, opened, cap), AREA)
}

fn items(found: &[Placed]) -> Vec<(Item, u8)> {
    found.iter().map(|tile| (tile.item(), tile.depth())).collect()
}

#[test]
fn one_level_shows_the_indexed_folders_heaviest_first_filling_the_area() {
    let found = placed(1, &HashSet::new(), Measure::Bytes, 100);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0), (Item::Entry(id(7)), 0)]);
    let area: u64 = found.iter().map(|tile| tile.tile().area()).sum();
    assert_eq!(area, AREA.area());
    assert!(found[0].openable(), "D: holds more and has room to show it");
    assert!(!found[0].holds(), "one level shows no contents");
    assert_eq!(found.iter().map(|tile| tile.group()).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(found[0].weight().bytes(), 1150);
}

#[test]
fn two_levels_show_the_folders_inside_within_their_folder() {
    let found = placed(2, &HashSet::new(), Measure::Bytes, 100);
    let inside: Vec<(Item, u8)> =
        items(&found).into_iter().filter(|&(_, depth)| depth == 1).collect();
    assert_eq!(inside, [(Item::Entry(id(4)), 1), (Item::Entry(id(1)), 1)], "b before a");
    let drive = found[0].tile();
    for tile in found.iter().filter(|tile| tile.depth() == 1 && tile.item() != Item::Entry(id(8))) {
        let inner = tile.tile();
        assert!(
            inner.left() >= drive.left() && inner.top() > drive.top(),
            "{inner:?} in {drive:?}"
        );
        assert!(
            inner.left().saturating_add(inner.width())
                <= drive.left().saturating_add(drive.width())
        );
    }
    assert!(!found[0].openable(), "opened already");
    assert!(found[0].holds(), "D: shows what it holds");
    assert!(!found[1].holds(), "E: is too narrow to show anything inside");
    assert!(
        found.iter().filter(|tile| tile.depth() == 1).all(|tile| !tile.holds()),
        "the last level"
    );
    for tile in &found {
        let top = usize::from(tile.tile().left() >= found[1].tile().left());
        assert_eq!(tile.group(), top, "{tile:?} shares the group of the indexed folder it is in");
    }
}

#[test]
fn an_opened_folder_shows_two_more_levels() {
    let opened: HashSet<EntryId> = iter::once(id(0)).collect();
    let found = placed(1, &opened, Measure::Bytes, 100);
    let shown: HashSet<Item> = found.iter().map(|tile| tile.item()).collect();
    for inside in [id(1), id(4), id(5)] {
        assert!(shown.contains(&Item::Entry(inside)), "{inside:?}");
    }
    assert!(!shown.contains(&Item::Entry(id(8))), "E: was not opened");
}

#[test]
fn the_cap_limits_the_tiles_and_counting_weighs_by_entries() {
    assert_eq!(placed(5, &HashSet::new(), Measure::Bytes, 3).len(), 3);
    let counted = placed(1, &HashSet::new(), Measure::Entries, 100);
    assert_eq!(counted[0].weight().entries(), 3, "D: holds three listed files");
    assert_eq!(counted[1].weight().entries(), 1);
}

#[test]
fn items_too_small_to_see_merge_into_the_rest_of_their_folder() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &files());
    let tiny = Tile::new(0, 0, 12, 10);
    let found =
        plan(&snapshot, &footprint, &View::new(Measure::Bytes, 1, &HashSet::new(), 100), tiny);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0), (Item::Rest(None), 0)], "E: is too small");
    assert_eq!(found[1].weight().bytes(), 7);
}

#[test]
fn a_single_indexed_folder_is_not_one_box_the_map_starts_inside_it() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(2), id(3), id(6)]);
    let found =
        plan(&snapshot, &footprint, &View::new(Measure::Bytes, 1, &HashSet::new(), 100), AREA);
    assert_eq!(items(&found), [(Item::Entry(id(4)), 0), (Item::Entry(id(1)), 0)], "b and a in D:");
    assert_eq!(found.iter().map(|tile| tile.group()).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn the_rest_of_a_folder_is_what_lies_inside_it_apart_from_its_tiles_not_the_folder_itself() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(0), id(1), id(2), id(3)]);
    let opened = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Entries, 2, &opened, 100), AREA);
    let expected = [(Item::Entry(id(1)), 0), (Item::Entry(id(2)), 1), (Item::Entry(id(3)), 1)];
    assert_eq!(items(&found), expected, "no Other tile for D: or a themselves");
}

#[test]
fn a_cap_that_fits_every_tile_merges_nothing_and_one_short_makes_room_for_the_rest() {
    let none = HashSet::new();
    let fits = placed(1, &none, Measure::Bytes, 2);
    assert_eq!(items(&fits), [(Item::Entry(id(0)), 0), (Item::Entry(id(7)), 0)], "no Other tile");
    let short = placed(2, &none, Measure::Bytes, 3);
    let expected = [(Item::Entry(id(0)), 0), (Item::Entry(id(7)), 0), (Item::Rest(Some(id(0))), 1)];
    assert_eq!(items(&short), expected, "one tile left in D: goes to the rest of it");
    assert_eq!(short[2].weight().bytes(), 1150);
}

#[test]
fn a_folder_shows_its_contents_only_inside_a_strip_wide_and_tall_enough() {
    assert_eq!(inner(Tile::new(10, 20, 12, 28)), Some(Tile::new(12, 38, 8, 8)), "the smallest");
    for (width, height) in [(11, 28), (12, 27), (400, 27), (11, 400), (3, 400), (400, 10)] {
        assert_eq!(inner(Tile::new(0, 0, width, height)), None, "{width} by {height}");
    }
}

#[test]
fn only_a_tile_wide_and_tall_enough_offers_more_levels() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &files());
    let opened = HashSet::new();
    let view = View::new(Measure::Bytes, 1, &opened, 100);
    let flat = plan(&snapshot, &footprint, &view, Tile::new(0, 0, 400, 47));
    assert!(!flat[0].openable(), "wide but too short");
    let narrow = plan(&snapshot, &footprint, &view, Tile::new(0, 0, 79, 400));
    assert!(!narrow[0].openable(), "tall but too narrow");
    let room = plan(&snapshot, &footprint, &view, Tile::new(0, 0, 81, 48));
    assert_eq!(
        (room[0].tile().width(), room[0].tile().height()),
        (80, 48),
        "D: takes 1150 of 1157"
    );
    assert!(room[0].openable(), "just enough");
}

#[test]
fn a_listed_folder_with_nothing_listed_inside_offers_no_more_levels() {
    let snapshot = drives();
    let opened = HashSet::new();
    let view = View::new(Measure::Entries, 1, &opened, 100);
    let empty = plan(&snapshot, &Footprint::of(&snapshot, &[id(1)]), &view, AREA);
    assert_eq!(items(&empty), [(Item::Entry(id(1)), 0)]);
    assert!(!empty[0].openable(), "a holds nothing listed");
    let full = plan(&snapshot, &Footprint::of(&snapshot, &[id(1), id(2)]), &view, AREA);
    assert!(full[0].openable(), "a holds x.txt");
}

#[test]
fn a_single_file_listed_at_the_top_is_its_own_tile() {
    let index = index_of(&[("top.bin", Meta::file(5, 0)), ("D:", Meta::dir(0))]);
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let footprint = Footprint::of(&snapshot, &[id(0)]);
    let opened = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Bytes, 2, &opened, 100), AREA);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0)], "not the rest of a file");
}

#[test]
fn a_single_indexed_folder_listed_alone_is_shown_itself() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(0)]);
    let opened = HashSet::new();
    let found = plan(&snapshot, &footprint, &View::new(Measure::Entries, 2, &opened, 100), AREA);
    assert_eq!(items(&found), [(Item::Entry(id(0)), 0)], "D: holds nothing listed to start in");
}
