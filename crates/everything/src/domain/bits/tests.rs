use super::Bits;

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
fn bits_can_be_cleared_and_tell_when_none_are_set() {
    let mut bits = Bits::default();
    assert!(bits.is_empty());
    bits.insert(130);
    bits.insert(2);
    assert!(!bits.is_empty());
    bits.remove(130);
    bits.remove(7_000);
    assert_eq!(bits.ones().collect::<Vec<_>>(), [2]);
    bits.remove(2);
    assert!(bits.is_empty());
}
