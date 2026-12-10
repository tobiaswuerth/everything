use alloc::sync::Arc;

use super::{points, reveal, whole};
use crate::app::results::{Change, Results};
use crate::domain::index::{Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::index_of;

#[test]
fn lengths_become_whole_points_rounded_down_and_kept_in_range() {
    let found: Vec<u32> =
        [0.0, 0.99, 1.0, 359.6, f32::from(u16::MAX), 1e9, -4.0, f32::NAN, f32::INFINITY]
            .into_iter()
            .map(whole)
            .collect();
    let most = u32::from(u16::MAX);
    assert_eq!(found, [0, 0, 1, 359, most, most, 0, 0, most]);
    assert_eq!([points(0), points(360), points(70_000)], [0.0, 360.0, f32::from(u16::MAX)]);
}

fn listed(query: &str) -> Results {
    let index = index_of(&[
        ("R", Meta::dir(0)),
        ("R\\a.txt", Meta::file(1, 1)),
        ("R\\sub", Meta::dir(0)),
        ("R\\sub\\b.txt", Meta::file(2, 1)),
    ]);
    let snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
    let mut results = Results::new();
    results.replace(Arc::new(snapshot), Change::Fresh);
    results.set_query(query);
    results
}

#[test]
fn a_tile_leads_to_its_row_and_selects_it() {
    let mut results = listed("a.txt");
    assert_eq!(reveal(&mut results, "R\\a.txt"), Some(0));
    assert!(results.view().2.picked().is_some());
}

#[test]
fn a_tile_below_no_indexed_root_leads_nowhere() {
    let mut results = listed("");
    assert_eq!(reveal(&mut results, "Z:\\nowhere"), None);
    assert!(results.view().2.picked().is_none());
}

#[test]
fn a_tile_of_a_folder_with_nothing_listed_in_it_leads_nowhere() {
    let mut results = listed("a.txt");
    assert_eq!(reveal(&mut results, "R\\sub"), None);
    assert!(results.view().2.picked().is_none());
}
