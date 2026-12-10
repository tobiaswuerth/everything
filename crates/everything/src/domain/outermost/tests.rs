use alloc::sync::Arc;

use super::outermost;
use crate::domain::index::{EntryId, Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::index_of;

// D: 0, docs 1, docs\a.txt 2, docs\old 3, docs\old\b.txt 4, song.mp3 5.
fn drive() -> Snapshot {
    let index = index_of(&[
        ("D:", Meta::dir(0)),
        ("D:\\docs", Meta::dir(0)),
        ("D:\\docs\\a.txt", Meta::file(1, 0)),
        ("D:\\docs\\old", Meta::dir(0)),
        ("D:\\docs\\old\\b.txt", Meta::file(2, 0)),
        ("D:\\song.mp3", Meta::file(3, 0)),
    ]);
    Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET)
}

fn ids(raws: &[u32]) -> Vec<EntryId> {
    raws.iter().copied().map(EntryId::from_raw).collect()
}

#[test]
fn what_a_chosen_folder_holds_at_any_depth_is_left_out_and_the_order_kept() {
    assert_eq!(outermost(&drive(), &ids(&[4, 5, 2, 1, 3])), ids(&[5, 1]));
}

#[test]
fn entries_side_by_side_all_stay() {
    assert_eq!(outermost(&drive(), &ids(&[5, 2, 3])), ids(&[5, 2, 3]));
    assert_eq!(outermost(&drive(), &[]), ids(&[]));
}
