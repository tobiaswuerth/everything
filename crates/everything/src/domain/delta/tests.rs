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
