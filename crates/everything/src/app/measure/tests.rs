use alloc::sync::Arc;

use super::Measurer;
use crate::domain::footprint::Weight;
use crate::domain::index::{EntryId, Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{FailingSpawner, HeldSpawner, InlineSpawner, index_of};

// D: 0, a.txt 1, b.txt 2.
fn drive() -> Arc<Snapshot> {
    let index = index_of(&[
        ("D:", Meta::dir(0)),
        ("D:\\a.txt", Meta::file(10, 0)),
        ("D:\\b.txt", Meta::file(20, 0)),
    ]);
    Arc::new(Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET))
}

const fn id(raw: u32) -> EntryId {
    EntryId::from_raw(raw)
}

fn measured(measurer: &mut Measurer) -> Option<(Weight, bool)> {
    measurer.measured().map(|map| (map.footprint().weight(map.snapshot(), id(0)), map.current()))
}

#[test]
fn a_listing_is_measured_once_away_from_the_window_with_its_snapshot() {
    let snapshot = drive();
    let held = HeldSpawner::default();
    let mut measurer = Measurer::new(Box::new(held.clone()));
    assert_eq!(measured(&mut measurer), None, "nothing asked yet");
    measurer.measure((1, String::new()), &snapshot, &[id(1), id(2)]).expect("started");
    measurer.measure((1, String::new()), &snapshot, &[id(1), id(2)]).expect("asked again");
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)", "the same listing is measured once");
    assert_eq!(measured(&mut measurer), None, "still measuring");
    held.run_all();
    assert_eq!(measured(&mut measurer), Some((Weight::new(30, 2), true)));
    let map = measurer.measured().expect("measured");
    assert!(Arc::ptr_eq(map.snapshot(), &snapshot), "drawn from the snapshot it was measured in");
}

#[test]
fn one_listing_is_measured_at_a_time_and_the_last_footprint_shows_meanwhile() {
    let snapshot = drive();
    let held = HeldSpawner::default();
    let mut measurer = Measurer::new(Box::new(held.clone()));
    measurer.measure((1, String::new()), &snapshot, &[id(1), id(2)]).expect("first");
    held.run_all();
    measurer.measure((1, "a".to_owned()), &snapshot, &[id(1)]).expect("searched");
    measurer.measure((1, "b".to_owned()), &snapshot, &[id(2)]).expect("searched on");
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)", "b waits for a");
    assert_eq!(measured(&mut measurer), Some((Weight::new(30, 2), false)), "stale meanwhile");
    held.run_all();
    measurer.measure((1, "b".to_owned()), &snapshot, &[id(2)]).expect("asked again");
    assert_eq!(format!("{held:?}"), "HeldSpawner(1 jobs)", "b starts once a is done");
    assert_eq!(measured(&mut measurer), Some((Weight::new(10, 1), false)), "a shows meanwhile");
    held.run_all();
    assert_eq!(measured(&mut measurer), Some((Weight::new(20, 1), true)));
}

#[test]
fn inline_measuring_is_current_at_once() {
    let snapshot = drive();
    let mut measurer = Measurer::new(Box::new(InlineSpawner));
    measurer.measure((7, "x".to_owned()), &snapshot, &[id(2)]).expect("measured");
    assert_eq!(measured(&mut measurer), Some((Weight::new(20, 1), true)));
}

#[test]
fn a_listing_that_cannot_be_measured_says_so_and_is_asked_again() {
    let snapshot = drive();
    let mut measurer = Measurer::new(Box::new(FailingSpawner));
    let refused = measurer.measure((1, String::new()), &snapshot, &[id(1)]);
    assert_eq!(refused, Err("could not measure the listed rows: no threads left".to_owned()));
    assert_eq!(measurer.measure((1, String::new()), &snapshot, &[id(1)]), refused, "asked again");
    assert_eq!(measured(&mut measurer), None);
}
