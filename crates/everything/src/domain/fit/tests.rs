use proptest::prelude::*;

use super::fitted;

const BOUNDS: (u32, u32) = (40, 4000);

#[test]
fn widths_grow_or_shrink_in_proportion_to_fill_the_room() {
    assert_eq!(fitted(&[100, 300], 800, BOUNDS), [200, 600]);
    assert_eq!(fitted(&[200, 600], 400, BOUNDS), [100, 300]);
    assert_eq!(fitted(&[100, 100, 100], 301, BOUNDS), [101, 100, 100], "the rest goes first");
}

#[test]
fn no_width_falls_below_the_least_and_the_others_share_what_is_left() {
    assert_eq!(fitted(&[40, 1000], 200, BOUNDS), [40, 160]);
    assert_eq!(fitted(&[100, 100], 50, BOUNDS), [40, 40], "too little room: cut off");
    assert_eq!(fitted(&[100], 10_000, BOUNDS), [4000], "too much room: not filled");
    assert_eq!(fitted(&[], 500, BOUNDS), Vec::<u32>::new());
    assert_eq!(fitted(&[0, 0], 500, BOUNDS), [250, 250], "no widths to go by: even shares");
}

#[test]
fn a_share_just_above_the_most_is_held_at_it_and_the_rest_goes_elsewhere() {
    // 2/3 of 5 is 3.33: rounded down it would take the point left over and pass the most.
    assert_eq!(fitted(&[2, 1], 5, (1, 3)), [3, 2]);
    assert_eq!(fitted(&[10, 1], 10, (1, 5)), [5, 5], "far above the most");
    assert_eq!(fitted(&[1, 1], 10, (1, 5)), [5, 5], "exactly the most");
}

#[test]
fn a_room_just_wide_enough_for_the_least_holds_every_column_at_it() {
    // Holding the wide column at its most first would leave the other less than its least.
    assert_eq!(fitted(&[1649, 0], 18, (9, 10)), [9, 9]);
}

#[test]
fn a_point_left_over_goes_to_a_column_that_can_still_grow() {
    // The first column is held at the most, so the point rounding leaves over goes to the next.
    assert_eq!(fitted(&[100, 1, 1], 8, (1, 5)), [5, 2, 1]);
}

proptest! {
    #[test]
    fn fitted_widths_fill_the_room_within_bounds_and_keep_their_order(
        widths in prop::collection::vec(0_u32..=4000, 1..8),
        least in 1_u32..60,
        span in 0_u32..400,
        share in 0_u32..=1000,
    ) {
        let most = least.saturating_add(span);
        let count = u32::try_from(widths.len()).unwrap_or(u32::MAX);
        let spare = most.saturating_sub(least).saturating_mul(count).saturating_mul(share).div_euclid(1000);
        let room = least.saturating_mul(count).saturating_add(spare);
        let found = fitted(&widths, room, (least, most));
        prop_assert_eq!(found.iter().sum::<u32>(), room, "{:?} {:?}", widths, found);
        prop_assert!(found.iter().all(|&width| (least..=most).contains(&width)), "{found:?}");
        for (left, right) in widths.iter().zip(&found).flat_map(|first| widths.iter().zip(&found).map(move |second| (first, second))) {
            if left.0 < right.0 {
                prop_assert!(*left.1 <= right.1.saturating_add(1), "{widths:?} {found:?}");
            }
        }
    }
}
