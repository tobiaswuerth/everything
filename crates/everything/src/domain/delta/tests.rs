use super::{Bits, Delta};
use crate::domain::index::{EntryId, Meta};

#[test]
fn bits_hold_any_slot_and_count_them() {
    let mut bits = Bits::default();
    assert!(!bits.contains(0) && !bits.contains(1_000));
    for slot in [0, 63, 64, 1_000] {
        bits.insert(slot);
    }
    bits.insert(64);
    assert!(bits.contains(0) && bits.contains(63) && bits.contains(64) && bits.contains(1_000));
    assert!(!bits.contains(1) && !bits.contains(65) && !bits.contains(5_000));
    assert_eq!(bits.count(), 4);
}

#[test]
fn bits_list_their_slots_and_cut_below_a_slot() {
    let mut bits = Bits::default();
    for slot in [3, 64, 70, 200] {
        bits.insert(slot);
    }
    assert_eq!(bits.ones().collect::<Vec<_>>(), [3, 64, 70, 200]);
    assert_eq!(bits.below(70).ones().collect::<Vec<_>>(), [3, 64]);
    assert_eq!(bits.below(64).ones().collect::<Vec<_>>(), [3]);
    assert_eq!(bits.below(1_000).count(), 4);
    assert_eq!(Bits::default().below(5).count(), 0);
}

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
