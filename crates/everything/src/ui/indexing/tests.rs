use core::time::Duration;

use super::Indexing;

const AT: Duration = Duration::from_secs(10);

#[test]
fn the_first_generation_seen_does_not_ring() {
    let mut indexing = Indexing::default();
    assert_eq!(indexing.ringing(3, AT), None);
    assert_eq!(indexing.ringing(3, AT.saturating_add(Duration::from_secs(1))), None);
}

#[test]
fn a_change_rings_for_a_moment_and_says_how_much_longer() {
    let mut indexing = Indexing::default();
    assert_eq!(indexing.ringing(3, AT), None);
    assert_eq!(indexing.ringing(4, AT), Some(Duration::from_millis(1500)));
    let later = AT.saturating_add(Duration::from_millis(1000));
    assert_eq!(indexing.ringing(4, later), Some(Duration::from_millis(500)));
    assert_eq!(indexing.ringing(4, AT.saturating_add(Duration::from_millis(1500))), None);
}

#[test]
fn a_further_change_rings_again_from_its_own_time() {
    let mut indexing = Indexing::default();
    assert_eq!(indexing.ringing(3, AT), None);
    assert_eq!(indexing.ringing(4, AT), Some(Duration::from_millis(1500)));
    let later = AT.saturating_add(Duration::from_secs(5));
    assert_eq!(indexing.ringing(5, later), Some(Duration::from_millis(1500)));
}
