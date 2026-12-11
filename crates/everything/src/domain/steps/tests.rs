use proptest::prelude::*;

use super::{Step, step};

fn shown(size: u64, coarse: bool) -> Option<(u16, u8)> {
    step(size, coarse).map(|found| (found.count(), found.unit()))
}

#[test]
fn sizes_fall_to_the_round_size_at_or_below_them() {
    assert_eq!(shown(0, false), None, "no bytes");
    assert_eq!(shown(1, false), Some((1, 0)));
    assert_eq!(shown(4, false), Some((2, 0)));
    assert_eq!(shown(999, false), Some((500, 0)));
    assert_eq!(shown(1023, false), Some((500, 0)), "below a kilobyte");
    assert_eq!(shown(1024, false), Some((1, 1)));
    assert_eq!(shown(7 * 1024, false), Some((5, 1)));
    assert_eq!(shown(5_400_000, false), Some((5, 2)), "5.15 MB");
    assert_eq!(shown(u64::MAX, false), Some((10, 6)), "16 EB");
}

#[test]
fn coarse_steps_are_powers_of_ten_alone() {
    assert_eq!(shown(7 * 1024, true), Some((1, 1)));
    assert_eq!(shown(70 * 1024, true), Some((10, 1)));
    assert_eq!(shown(700 * 1024, true), Some((100, 1)));
    assert_eq!(shown(1023, true), Some((100, 0)));
}

proptest! {
    #[test]
    fn a_step_is_round_at_most_the_size_and_grows_with_it(size in 1_u64.., other in 1_u64.., coarse: bool) {
        let found: Step = step(size, coarse).expect("a step for any bytes");
        let bytes = u128::from(found.count()).saturating_mul(1024_u128.pow(u32::from(found.unit())));
        prop_assert!(bytes <= u128::from(size));
        let rounds: &[u16] = if coarse { &[1, 10, 100] } else { &[1, 2, 5, 10, 20, 50, 100, 200, 500] };
        prop_assert!(rounds.contains(&found.count()));
        if size <= other {
            let next = step(other, coarse).expect("a step");
            prop_assert!((found.unit(), found.count()) <= (next.unit(), next.count()));
        }
    }
}
