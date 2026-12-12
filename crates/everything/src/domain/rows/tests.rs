use alloc::sync::Arc;
use core::cell::Cell;

use proptest::prelude::*;

use super::{Rows, merged, sort_key, sorted};
use crate::domain::index::{EntryId, Meta, NAMES_BUDGET};
use crate::domain::merge::{MergeError, Renumbering, compacted, purged, updated};
use crate::domain::order::{Catalog, Column, Direction};
use crate::domain::search::Query;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{Step, build, changed, flat_index, index_of, initial, relists, root};

const QUERIES: [&str; 6] = ["", "a", "\u{3c3}", "b a", "r\\b", "inner"];

// Names that differ only in case or in the form of a letter fold alike, so their order rests on
// the exact name.
const NAMES: &str = "[aAbB\u{e4}\u{c4}\u{3c2}\u{3c3}]{1,2}";
// Windows' zero time, 1601-01-01, which a listing reports for a time never set.
const ZERO_TIME: i64 = -11_644_473_600;

fn rounds() -> impl Strategy<Value = Vec<Vec<Step>>> {
    let step = (0..4_u8, 0..50_usize, NAMES, 0..9_u64);
    prop::collection::vec(prop::collection::vec(step, 0..6), 1..4)
}

fn rows(snapshot: &Snapshot, text: &str, column: Column, direction: Direction) -> Vec<EntryId> {
    sorted(snapshot, &Query::parse(text).matching(snapshot), column, direction).to_vec()
}

proptest! {
    #[test]
    fn rows_over_a_delta_equal_rows_over_the_merged_index(
        names in prop::collection::vec(NAMES, 1..12),
        rounds in rounds()
    ) {
        // One worker: each case runs many tiny parallel steps, and handing each of them to a pool
        // of many threads makes the test crawl on a busy machine.
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("a pool");
        pool.install(|| merged_rows_agree(&names, &rounds))?;
    }
}

fn failed(error: MergeError) -> TestCaseError {
    TestCaseError::fail(error.to_string())
}

fn merged_rows_agree(names: &[String], rounds: &[Vec<Step>]) -> Result<(), TestCaseError> {
    let mut model = initial(names);
    let mut live = Snapshot::new(Arc::new(Catalog::new(build(&model, &root()).0)), NAMES_BUDGET);
    for round in rounds {
        let (folders, _gone) = changed(&mut model, round);
        live = updated(&live, relists(&live, &model, &folders)).map_err(failed)?;
    }
    let (index, renumbering) = compacted(&live, NAMES_BUDGET).map_err(failed)?;
    let merged = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let (clean, moves) = purged(live.clone()).map_err(failed)?;
    prop_assert_eq!(clean.delta().sizes(), (live.delta().sizes().0, 0), "nothing dead is kept");
    agree(&live, &clean, &moves)?;
    agree(&live, &merged, &renumbering)
}

fn agree(
    live: &Snapshot,
    other: &Snapshot,
    renumbering: &Renumbering,
) -> Result<(), TestCaseError> {
    for text in QUERIES {
        for column in Column::ALL {
            for direction in [Direction::Ascending, Direction::Descending] {
                let moved: Option<Vec<EntryId>> = rows(live, text, column, direction)
                    .into_iter()
                    .map(|id| renumbering.get(id))
                    .collect();
                let expected = rows(other, text, column, direction);
                prop_assert_eq!(moved, Some(expected), "{:?} {:?} {:?}", text, column, direction);
            }
        }
    }
    Ok(())
}

#[test]
fn merging_computes_a_key_once_per_extra_row_and_once_per_probe_of_the_rows() {
    let main: Vec<EntryId> = (0..500).map(|number| EntryId::from_raw(number * 2)).collect();
    let extra: Vec<EntryId> =
        (0..100).rev().map(|number| EntryId::from_raw(number * 9 + 1)).collect();
    let keys = Cell::new(0_u32);
    let rows = merged(main.clone(), &extra, |id| {
        keys.set(keys.get() + 1);
        id.raw()
    });
    let mut expected = [main.as_slice(), &extra].concat();
    expected.sort_unstable();
    assert_eq!(rows, expected);
    let probes = main.len().bit_width() + 1;
    assert!(keys.get() <= 100 * (1 + probes), "{} keys", keys.get());
}

#[test]
fn merging_places_the_extra_rows_into_the_buffer_of_the_main_rows() {
    let mut main = Vec::with_capacity(5);
    main.extend([0, 2, 4].map(EntryId::from_raw));
    let buffer = main.as_ptr();
    let rows = merged(main, &[EntryId::from_raw(3), EntryId::from_raw(1)], EntryId::raw);
    assert_eq!(rows, [0, 1, 2, 3, 4].map(EntryId::from_raw));
    assert_eq!(rows.as_ptr(), buffer, "not copied");
}

#[test]
fn rows_merged_with_live_changes_take_no_more_room_than_they_hold() {
    let names: Vec<String> = (0..100_u32).map(|number| format!("a{number}")).collect();
    let index = flat_index(names.iter().map(|name| (name.as_str(), Meta::file(1, 1))));
    let mut snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let root = EntryId::from_raw(0);
    let _added = snapshot.delta_mut().added_mut().add(root, "a new", Meta::file(1, 1));
    let matches = Query::parse("a").matching(&snapshot);
    let Rows::Listed(rows) = sorted(&snapshot, &matches, Column::Name, Direction::Ascending) else {
        panic!("rows merged with live changes are listed");
    };
    assert_eq!((rows.len(), rows.capacity()), (101, 101));
}

#[test]
fn an_empty_query_without_live_changes_shows_the_sort_order_without_copying_it() {
    let index =
        index_of(&[("R", Meta::dir(0)), ("R\\b", Meta::file(1, 2)), ("R\\a", Meta::dir(3))]);
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let matches = Query::parse("").matching(&snapshot);
    for column in Column::ALL {
        let rows = sorted(&snapshot, &matches, column, Direction::Ascending);
        assert_eq!(rows.as_ptr(), snapshot.main().order(column).as_ptr(), "{column:?}");
    }
}

#[test]
fn in_path_order_roots_come_first_by_name_and_folders_before_their_contents() {
    let index = index_of(&[("B", Meta::dir(0)), ("B\\inner", Meta::dir(0)), ("A", Meta::dir(0))]);
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let key = |raw| sort_key(&snapshot, Column::Path, EntryId::from_raw(raw));
    let (second, inner, first) = (key(0), key(1), key(2));
    assert!(first < second, "roots by name");
    assert!(inner > first, "roots first");
    assert!(first < inner);
}

fn names(snapshot: &Snapshot, rows: Vec<EntryId>) -> Vec<String> {
    rows.into_iter().map(|id| snapshot.name(id).to_owned()).collect()
}

#[test]
fn entries_without_a_date_come_last_in_either_direction() {
    let index = flat_index([
        ("unset", Meta::file(1, 0)),
        ("old", Meta::file(1, 100)),
        ("never", Meta::file(1, ZERO_TIME)),
        ("new", Meta::file(1, 200)),
        ("far", Meta::file(1, i64::MAX)),
    ]);
    let mut snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let undated = |mut tail: Vec<String>| {
        tail.sort();
        tail
    };
    for direction in [Direction::Ascending, Direction::Descending] {
        let listed = names(&snapshot, rows(&snapshot, "", Column::Modified, direction));
        let dated = if direction == Direction::Ascending { ["old", "new"] } else { ["new", "old"] };
        assert_eq!(listed[..2], dated, "{direction:?}: {listed:?}");
        assert_eq!(undated(listed[2..].to_vec()), ["R:", "far", "never", "unset"]);
    }
    let root = EntryId::from_raw(0);
    let _added = snapshot.delta_mut().added_mut().add(root, "fresh", Meta::file(1, 0));
    let listed = names(&snapshot, rows(&snapshot, "", Column::Modified, Direction::Descending));
    assert_eq!(listed[..2], ["new", "old"], "with a live change: {listed:?}");
}
