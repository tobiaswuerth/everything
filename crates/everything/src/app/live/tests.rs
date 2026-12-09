use core::ops::Range;
use core::time::Duration;
use std::path::{Path, PathBuf};

use super::{Due, Live, MAX_PENDING};
use crate::test_support::FakeFeed;

const TEN_MINUTES: Option<Duration> = Some(Duration::from_mins(10));

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn millis(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn following(complete: bool) -> (Live, FakeFeed) {
    let feed = FakeFeed::default();
    let mut live = Live::default();
    live.follow(Box::new(feed.clone()), complete);
    (live, feed)
}

fn relisted(due: Due) -> Vec<PathBuf> {
    match due {
        Due::Relist(changes) => changes.folders().map(Path::to_path_buf).collect(),
        Due::Idle | Due::Rescan | Due::Wait(_) => Vec::new(),
    }
}

#[test]
fn a_burst_of_changes_is_relisted_once_it_has_been_quiet_for_a_second() {
    let (mut live, feed) = following(true);
    assert_eq!(live.due(seconds(5), None), Due::Idle, "nothing to do");
    feed.changed(&PathBuf::from("C:\\a"));
    assert_eq!(live.due(seconds(5), None), Due::Wait(seconds(1)));
    feed.changed(&PathBuf::from("C:\\b"));
    feed.changed(&PathBuf::from("C:\\a"));
    assert_eq!(live.due(millis(5_600), None), Due::Wait(millis(400)), "measured from the first");
    let folders = relisted(live.due(seconds(6), None));
    assert_eq!(folders, [PathBuf::from("C:\\a"), PathBuf::from("C:\\b")]);
    assert_eq!(live.due(seconds(6), None), Due::Idle, "taken");
}

#[test]
fn updates_are_spaced_by_twice_their_cost_but_at_least_two_seconds() {
    let (mut live, feed) = following(true);
    feed.changed(&PathBuf::from("C:\\a"));
    let _first = live.due(seconds(1), None);
    assert_eq!(relisted(live.due(seconds(2), None)).len(), 1);
    live.relisted(seconds(3));
    feed.changed(&PathBuf::from("C:\\b"));
    assert_eq!(live.due(seconds(5), None), Due::Wait(seconds(6)), "the update took 3 s");
    assert_eq!(relisted(live.due(seconds(11), None)).len(), 1);
    live.relisted(Duration::ZERO);
    feed.changed(&PathBuf::from("C:\\c"));
    assert_eq!(live.due(millis(11_100), None), Due::Wait(millis(1_900)), "two seconds at least");
}

#[test]
fn a_refused_start_is_retried_as_a_full_rescan_only_while_changes_are_followed() {
    let (mut live, _feed) = following(true);
    live.refused(seconds(10));
    assert_eq!(live.due(seconds(11), None), Due::Wait(seconds(1)), "two seconds later");
    assert_eq!(live.due(seconds(12), None), Due::Rescan);
    live.wait(seconds(20), true);
    live.scanned(seconds(80));
    live.refused(seconds(90));
    assert_eq!(live.due(seconds(91), None), Due::Wait(seconds(109)), "120 s after a 60 s scan");
    live.unfollow();
    live.refused(seconds(300));
    assert_eq!(live.due(seconds(400), None), Due::Idle, "periodic rescans cover it");
}

#[test]
fn an_overflow_asks_for_a_full_rescan_and_drops_what_was_pending() {
    let (mut live, feed) = following(true);
    feed.changed(&PathBuf::from("C:\\a"));
    feed.overflow();
    assert_eq!(live.due(seconds(1), None), Due::Rescan);
    assert_eq!(live.due(seconds(9), None), Due::Idle, "the scan covers the pending change");
}

#[test]
fn periodic_rescans_count_from_the_last_full_scan_and_the_earliest_wait_wins() {
    let (mut live, feed) = following(false);
    assert_eq!(live.due(seconds(1), TEN_MINUTES), Due::Idle, "no scan finished yet");
    live.scanned(seconds(30));
    assert_eq!(live.due(seconds(30), TEN_MINUTES), Due::Wait(seconds(600)));
    feed.changed(&PathBuf::from("C:\\a"));
    assert_eq!(live.due(seconds(31), TEN_MINUTES), Due::Wait(seconds(1)));
    assert_eq!(live.due(seconds(630), TEN_MINUTES), Due::Rescan, "the rescan wins");
    assert_eq!(live.due(seconds(631), TEN_MINUTES), Due::Wait(seconds(599)), "retried later");
}

#[test]
fn with_every_root_watched_periodic_rescans_are_off() {
    let (mut live, _feed) = following(true);
    live.scanned(seconds(0));
    assert_eq!(live.due(seconds(3_600), TEN_MINUTES), Due::Idle);
}

#[test]
fn without_a_feed_only_periodic_rescans_remain() {
    let (mut live, _feed) = following(true);
    live.unfollow();
    live.scanned(seconds(0));
    assert_eq!(live.due(seconds(1), TEN_MINUTES), Due::Wait(seconds(599)));
    assert_eq!(live.due(seconds(1), None), Due::Idle);
}

#[test]
fn following_a_new_feed_forgets_old_pending_changes() {
    let (mut live, feed) = following(true);
    feed.changed(&PathBuf::from("C:\\a"));
    let _seen = live.due(seconds(1), None);
    live.follow(Box::new(FakeFeed::default()), true);
    assert_eq!(live.due(seconds(9), None), Due::Idle);
}

#[test]
fn changes_seen_while_the_indexer_is_busy_count_from_when_they_were_seen() {
    let (mut live, feed) = following(true);
    feed.changed(&PathBuf::from("C:\\a"));
    live.wait(seconds(1), false);
    assert_eq!(relisted(live.due(seconds(10), None)), [PathBuf::from("C:\\a")], "quiet since 1 s");
}

#[test]
fn changes_lost_during_a_full_scan_rescan_only_after_twice_its_duration() {
    let (mut live, feed) = following(true);
    live.wait(seconds(10), true);
    feed.overflow();
    feed.changed(&PathBuf::from("C:\\a"));
    live.wait(seconds(40), true);
    live.scanned(seconds(70));
    assert_eq!(live.due(seconds(71), None), Due::Wait(seconds(119)), "60 s scan, 120 s apart");
    assert_eq!(live.due(seconds(190), None), Due::Rescan);
    live.scanned(seconds(200));
    feed.overflow();
    assert_eq!(live.due(seconds(201), None), Due::Rescan, "a scan not seen running sets no gap");
    live.wait(seconds(300), true);
    live.scanned(millis(300_500));
    feed.overflow();
    assert_eq!(live.due(seconds(301), None), Due::Wait(millis(1_500)), "at least two seconds");
}

fn changed(feed: &FakeFeed, numbers: Range<usize>) {
    for number in numbers {
        feed.changed(&PathBuf::from(format!("C:\\{number}")));
    }
}

#[test]
fn more_changed_folders_than_the_cap_are_replaced_by_one_full_rescan() {
    let (mut live, feed) = following(true);
    let half = MAX_PENDING.div_euclid(2);
    changed(&feed, 0..half);
    assert_eq!(live.due(seconds(1), None), Due::Wait(seconds(1)));
    changed(&feed, half..MAX_PENDING.saturating_add(1));
    assert_eq!(live.due(millis(1_500), None), Due::Rescan);
}

#[test]
fn as_many_changed_folders_as_the_cap_are_still_relisted() {
    let (mut live, feed) = following(true);
    changed(&feed, 0..MAX_PENDING);
    let _first = live.due(seconds(1), None);
    assert_eq!(relisted(live.due(seconds(2), None)).len(), MAX_PENDING);
}

#[test]
fn a_lost_update_asks_for_a_full_rescan() {
    let (mut live, _feed) = following(true);
    live.lose();
    assert_eq!(live.due(seconds(5), None), Due::Rescan);
}

#[test]
fn a_scan_replaced_before_it_ended_does_not_count_toward_the_next_ones_duration() {
    let (mut live, feed) = following(true);
    live.wait(seconds(10), true);
    live.follow(Box::new(feed.clone()), true);
    live.wait(seconds(100), true);
    live.scanned(seconds(130));
    feed.overflow();
    assert_eq!(live.due(seconds(131), None), Due::Wait(seconds(59)), "30 s scan, 60 s apart");
}
