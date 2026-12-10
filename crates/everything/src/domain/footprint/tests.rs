use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use core::iter;

use proptest::prelude::*;

use super::{Footprint, LARGEST_FILES, Measure, Weight, landing};
use crate::domain::index::{EntryId, IndexBuilder, Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::index_of;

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

fn set(ids: &[EntryId]) -> BTreeSet<EntryId> {
    ids.iter().copied().collect()
}

#[test]
fn every_folder_above_the_listed_rows_weighs_what_lies_below_it() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(2), id(3), id(6), id(8)]);
    assert_eq!(footprint.weight(&snapshot, id(0)), Weight::new(1150, 3), "D:");
    assert_eq!(footprint.weight(&snapshot, id(1)), Weight::new(150, 2), "a");
    assert_eq!(footprint.weight(&snapshot, id(4)), Weight::new(1000, 1), "b");
    assert_eq!(footprint.weight(&snapshot, id(5)), Weight::new(1000, 1), "deep");
    assert_eq!(footprint.weight(&snapshot, id(7)), Weight::new(7, 1), "E:");
    assert_eq!(footprint.weight(&snapshot, id(2)), Weight::new(100, 1), "x.txt");
    assert_eq!(footprint.children(None, Measure::Bytes), [id(0), id(7)], "the indexed folders");
    assert_eq!(footprint.children(Some(id(0)), Measure::Bytes), [id(4), id(1)], "b 1000, a 150");
    assert_eq!(footprint.children(Some(id(0)), Measure::Entries), [id(1), id(4)], "a 2, b 1");
    assert_eq!(footprint.children(Some(id(1)), Measure::Bytes), [id(2), id(3)], "x 100, y 50");
    assert_eq!(footprint.children(Some(id(5)), Measure::Entries), [id(6)]);
    assert_eq!(footprint.inside(&snapshot, None), Weight::new(1157, 4), "everything listed");
}

#[test]
fn a_listed_folder_counts_once_and_holds_only_listed_rows() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[id(1), id(2)]);
    assert_eq!(footprint.weight(&snapshot, id(1)), Weight::new(100, 2), "a and x.txt, not y.txt");
    assert_eq!(footprint.children(Some(id(1)), Measure::Bytes), [id(2)]);
    assert_eq!(footprint.children(Some(id(0)), Measure::Bytes), [id(1)]);
    assert_eq!(footprint.weight(&snapshot, id(4)), Weight::default(), "b holds nothing listed");
    assert_eq!(footprint.inside(&snapshot, Some(id(1))), Weight::new(100, 1), "below a: x.txt");
    assert_eq!(
        footprint.inside(&snapshot, Some(id(0))),
        Weight::new(100, 2),
        "D: is not listed itself"
    );
}

#[test]
fn nothing_listed_leaves_nothing_to_show() {
    let snapshot = drives();
    let footprint = Footprint::of(&snapshot, &[]);
    assert_eq!(footprint.children(None, Measure::Bytes), Vec::<EntryId>::new());
    assert_eq!(footprint.inside(&snapshot, None), Weight::default());
    assert_eq!(footprint.weight(&snapshot, id(0)), Weight::default());
    assert_eq!(footprint.weight(&snapshot, id(2)), Weight::new(100, 1), "a file weighs itself");
}

#[test]
fn only_the_largest_files_of_a_folder_are_kept_on_their_own() {
    let names: Vec<String> = (0..30_u64).map(|number| format!("D:\\many\\f{number}.bin")).collect();
    let mut entries = vec![("D:", Meta::dir(0)), ("D:\\many", Meta::dir(0))];
    for (position, name) in names.iter().enumerate() {
        entries.push((name.as_str(), Meta::file(u64::try_from(position).expect("small"), 0)));
    }
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index_of(&entries))), NAMES_BUDGET);
    let rows: Vec<EntryId> = (2..32_u32).map(id).collect();
    let footprint = Footprint::of(&snapshot, &rows);
    let kept = footprint.children(Some(id(1)), Measure::Bytes);
    assert_eq!(kept.len(), LARGEST_FILES);
    assert_eq!(kept.first(), Some(&id(31)), "largest first");
    let least = kept.last().map(|&smallest| footprint.weight(&snapshot, smallest));
    assert_eq!(least, Some(Weight::new(6, 1)), "the smallest six are left out");
    assert_eq!(footprint.weight(&snapshot, id(1)), Weight::new(435, 30), "but all of them weigh");
}

// A tree of folders and files, each in a folder chosen among the earlier ones, and the rows listed.
fn grown(shape: &[(usize, Option<u64>, bool)]) -> (Snapshot, Vec<EntryId>) {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let (mut folders, mut rows) = (Vec::new(), Vec::new());
    for (position, &(choice, size, listed)) in shape.iter().enumerate() {
        let parent = folders.get(choice).copied();
        let meta = size.map_or(Meta::dir(0), |bytes| Meta::file(bytes, 0));
        let id = builder.push(parent, &format!("n{position}"), meta).expect("fits");
        if size.is_none() {
            folders.push(id);
        }
        if listed {
            rows.push(id);
        }
    }
    (Snapshot::new(Arc::new(Catalog::new(builder.finish())), NAMES_BUDGET), rows)
}

// Walks up from every listed row, as the simplest footprint would.
fn walked(
    snapshot: &Snapshot,
    rows: &[EntryId],
) -> (BTreeMap<EntryId, Weight>, BTreeMap<Option<EntryId>, BTreeSet<EntryId>>) {
    let (mut totals, mut folders) =
        (BTreeMap::new(), BTreeMap::<Option<EntryId>, BTreeSet<EntryId>>::new());
    for &row in rows {
        let meta = snapshot.meta(row);
        let own = if meta.is_dir() { Weight::new(0, 1) } else { Weight::new(meta.size(), 1) };
        let mut node = Some(row);
        while let Some(current) = node {
            let parent = snapshot.parent(current);
            if snapshot.meta(current).is_dir() {
                let total: &mut Weight = totals.entry(current).or_default();
                *total = Weight::new(
                    total.bytes().saturating_add(own.bytes()),
                    total.entries().saturating_add(own.entries()),
                );
                let _new: bool = folders.entry(parent).or_default().insert(current);
            }
            node = parent;
        }
    }
    (totals, folders)
}

proptest! {
    #[test]
    fn folder_totals_and_folders_agree_with_walking_up_from_every_row(
        shape in prop::collection::vec((0_usize..12, prop::option::of(0_u64..1000), any::<bool>()), 1..60),
    ) {
        let (snapshot, rows) = grown(&shape);
        let footprint = Footprint::of(&snapshot, &rows);
        let (totals, folders) = walked(&snapshot, &rows);
        for raw in 0..u32::try_from(shape.len()).expect("small") {
            let entry = id(raw);
            if snapshot.meta(entry).is_dir() {
                let expected = totals.get(&entry).copied().unwrap_or_default();
                prop_assert_eq!(footprint.weight(&snapshot, entry), expected, "{:?}", entry);
            }
        }
        let parents = iter::once(None).chain((0..u32::try_from(shape.len()).expect("small")).map(|raw| Some(id(raw))));
        for parent in parents {
            let by_bytes = footprint.children(parent, Measure::Bytes);
            let by_entries = footprint.children(parent, Measure::Entries);
            prop_assert_eq!(set(by_bytes), set(by_entries), "both orders hold the same entries");
            let shown_folders: BTreeSet<EntryId> = by_bytes.iter().copied().filter(|&child| snapshot.meta(child).is_dir()).collect();
            prop_assert_eq!(shown_folders, folders.get(&parent).cloned().unwrap_or_default());
            let files = rows.iter().filter(|&&row| !snapshot.meta(row).is_dir() && snapshot.parent(row) == parent).count();
            let shown_files = by_bytes.iter().filter(|&&child| !snapshot.meta(child).is_dir()).count();
            prop_assert_eq!(shown_files, files.min(LARGEST_FILES));
            for (order, measure) in [(by_bytes, Measure::Bytes), (by_entries, Measure::Entries)] {
                let weights: Vec<u64> = order.iter().map(|&child| footprint.weight(&snapshot, child).by(measure)).collect();
                prop_assert!(weights.is_sorted_by(|heavier, lighter| heavier >= lighter), "heaviest first: {:?}", weights);
            }
        }
        let everything = rows.iter().fold(Weight::default(), |sum, &row| {
            let meta = snapshot.meta(row);
            sum.plus(Weight::new(if meta.is_dir() { 0 } else { meta.size() }, 1))
        });
        prop_assert_eq!(footprint.inside(&snapshot, None), everything);
    }
}

#[test]
fn a_tile_lands_on_its_row_or_else_on_the_first_row_inside_it() {
    let snapshot = drives();
    let rows = [id(8), id(6), id(4), id(2)];
    assert_eq!(landing(&snapshot, &rows, id(4)), Some((2, id(4))), "b is listed itself");
    assert_eq!(landing(&snapshot, &rows, id(5)), Some((1, id(6))), "deep holds z.bin");
    assert_eq!(landing(&snapshot, &rows, id(0)), Some((1, id(6))), "D: holds z.bin first");
    assert_eq!(landing(&snapshot, &rows, id(3)), None, "y.txt is not listed");
    assert_eq!(landing(&snapshot, &[], id(0)), None);
}

#[test]
fn a_file_listed_above_every_folder_weighs_at_the_top() {
    let index = index_of(&[
        ("top.bin", Meta::file(5, 0)),
        ("D:", Meta::dir(0)),
        ("D:\\x.txt", Meta::file(3, 0)),
    ]);
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let footprint = Footprint::of(&snapshot, &[id(0), id(1), id(2)]);
    assert_eq!(footprint.children(None, Measure::Bytes), [id(0), id(1)], "top.bin 5, D: 3");
    assert_eq!(footprint.inside(&snapshot, None), Weight::new(8, 3));
}
