use alloc::sync::Arc;
use core::cmp::Ordering;

use proptest::prelude::*;

use super::{compare, sorted};
use crate::domain::index::{EntryId, MAX_NAME_BYTES, Meta};
use crate::domain::merge::{MergeError, Renumbering, compacted, purged, updated};
use crate::domain::order::{Catalog, Column, Direction};
use crate::domain::search::Query;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{Step, build, changed, index_of, initial, relists, root};

const QUERIES: [&str; 5] = ["", "a", "e b", "r\\c", "inner"];

fn rounds() -> impl Strategy<Value = Vec<Vec<Step>>> {
    let step = (0..4_u8, 0..50_usize, "[a-e]{1,2}", 0..9_u64);
    prop::collection::vec(prop::collection::vec(step, 0..6), 1..4)
}

fn rows(snapshot: &Snapshot, text: &str, column: Column, direction: Direction) -> Vec<EntryId> {
    sorted(snapshot, &Query::parse(text).matching(snapshot), column, direction)
}

proptest! {
    #[test]
    fn rows_over_a_delta_equal_rows_over_the_merged_index(
        names in prop::collection::vec("[a-d]{1,2}", 1..12),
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
    let mut live = Snapshot::new(Arc::new(Catalog::new(build(&model, &root()).0)), MAX_NAME_BYTES);
    for round in rounds {
        let (folders, _gone) = changed(&mut model, round);
        live = updated(&live, relists(&live, &model, &folders)).map_err(failed)?;
    }
    let (index, renumbering) = compacted(&live, MAX_NAME_BYTES).map_err(failed)?;
    let merged = Snapshot::new(Arc::new(Catalog::new(index)), MAX_NAME_BYTES);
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
fn in_path_order_roots_come_first_by_name_and_folders_before_their_contents() {
    let index = index_of(&[("B", Meta::dir(0)), ("B\\inner", Meta::dir(0)), ("A", Meta::dir(0))]);
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index)), MAX_NAME_BYTES);
    let (second, inner, first) = (EntryId::from_raw(0), EntryId::from_raw(1), EntryId::from_raw(2));
    assert_eq!(compare(&snapshot, Column::Path, first, second), Ordering::Less, "roots by name");
    assert_eq!(compare(&snapshot, Column::Path, inner, first), Ordering::Greater, "roots first");
    assert_eq!(compare(&snapshot, Column::Path, first, inner), Ordering::Less);
}
