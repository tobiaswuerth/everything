use core::time::Duration;
use std::time::Instant;

use super::{Clock as _, MonotonicClock};

#[test]
fn the_monotonic_clock_counts_from_its_start() {
    let minute = Duration::from_mins(1);
    let started = Instant::now().checked_sub(minute).expect("the machine has run a minute");
    let clock = MonotonicClock(started);
    assert!(clock.now() >= minute);
    assert!(MonotonicClock::new().now() < minute, "a new clock starts now");
}
