use super::Delta;
use crate::domain::index::{BuildError, EntryId, Meta};

#[test]
fn a_delta_counts_each_removal_and_change_once() {
    let mut delta = Delta::new(10, 1_000);
    let added = delta.added_mut().add(EntryId::from_raw(0), "new", Meta::file(1, 1)).expect("fits");
    for _ in 0..2_u8 {
        delta.remove(EntryId::from_raw(3));
        delta.remove(added);
        delta.set_meta(EntryId::from_raw(4), Meta::dir(9));
    }
    assert_eq!(delta.sizes(), (2, 1), "one removed and one changed indexed entry, one dead");
    assert!(delta.changed().contains(4) && !delta.changed().contains(added.slot()));
}

#[test]
fn an_indexed_entry_changed_and_then_removed_counts_once() {
    let mut delta = Delta::new(10, 1_000);
    delta.set_meta(EntryId::from_raw(4), Meta::file(2, 2));
    delta.remove(EntryId::from_raw(4));
    assert_eq!(delta.sizes(), (1, 0));
}

#[test]
fn purging_refuses_a_live_entry_whose_added_folder_is_gone() {
    let mut delta = Delta::new(10, 1_000);
    let folder = delta.added_mut().add(EntryId::from_raw(0), "dir", Meta::dir(1)).expect("fits");
    let _file = delta.added_mut().add(folder, "inner", Meta::file(1, 1)).expect("fits");
    delta.remove(folder);
    assert_eq!(delta.purged().err(), Some(BuildError::UnknownParent));
}

#[test]
fn ids_beyond_the_largest_a_u32_holds_are_refused() {
    let mut delta = Delta::new(u32::MAX, 1_000);
    let top = EntryId::from_raw(0);
    assert_eq!(
        delta.added_mut().add(top, "last", Meta::file(1, 1)),
        Ok(EntryId::from_raw(u32::MAX))
    );
    assert_eq!(delta.added_mut().add(top, "past", Meta::file(1, 1)), Err(BuildError::Full));
}

#[test]
fn only_added_entries_have_an_added_parent() {
    let mut delta = Delta::new(10, 1_000);
    let top = EntryId::from_raw(3);
    let added = delta.added_mut().add(top, "new", Meta::file(1, 1)).expect("fits");
    assert_eq!(delta.added().parent(added), Some(top));
    assert_eq!(delta.added().parent(top), None, "an indexed entry's parent is the index's");
}
