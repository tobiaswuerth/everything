use super::Delta;
use crate::domain::index::{EntryId, Meta};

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
    assert!(delta.moved().contains(4) && !delta.moved().contains(added.slot()));
}
