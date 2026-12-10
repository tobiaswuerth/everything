use core::mem;
use core::time::Duration;

use crate::domain::changes::Changes;
use crate::system::watch::Feed;

#[cfg(test)]
mod tests;

// Past this many changed folders a full rescan is cheaper than keeping every path until it is
// relisted.
const MAX_PENDING: usize = 100_000;
const MIN_GAP: Duration = Duration::from_secs(2);
const QUIET: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Due {
    Idle,
    Relist(Changes),
    Rescan,
    Wait(Duration),
}

#[derive(Debug, Default)]
pub(crate) struct Live {
    began: Option<Duration>,
    complete: bool,
    feed: Option<Box<dyn Feed>>,
    pending: Changes,
    ready: Duration,
    relisting: Duration,
    rescan_ready: Duration,
    scanned: Option<Duration>,
    since: Option<Duration>,
}

impl Live {
    fn collect(&mut self, now: Duration) {
        let Some(feed) = self.feed.as_ref() else { return };
        let changes = feed.drain();
        let fresh = changes.folders().next().is_some();
        self.pending.merge(changes);
        if fresh {
            let _first: &mut Duration = self.since.get_or_insert(now);
            if self.pending.folders().nth(MAX_PENDING).is_some() {
                self.pending = Changes::lost();
            }
        }
    }

    pub(crate) fn due(&mut self, now: Duration, interval: Option<Duration>) -> Due {
        self.collect(now);
        let fallback = interval.filter(|_| !self.follows_everything());
        let periodic =
            self.scanned.zip(fallback).map(|(scanned, every)| scanned.saturating_add(every));
        let lost = self.pending.was_lost().then_some(self.rescan_ready);
        if lost.into_iter().chain(periodic).any(|due| now >= due) {
            self.scanned = Some(now);
            self.pending = Changes::default();
            self.since = None;
            return Due::Rescan;
        }
        let relist = self
            .since
            .filter(|_| lost.is_none())
            .map(|since| since.saturating_add(QUIET).max(self.ready));
        if relist.is_some_and(|due| now >= due) {
            self.since = None;
            self.relisting = now;
            return Due::Relist(mem::take(&mut self.pending));
        }
        let next = periodic.into_iter().chain(relist).chain(lost).min();
        next.map_or(Due::Idle, |due| Due::Wait(due.saturating_sub(now)))
    }

    pub(crate) fn follow(&mut self, feed: Box<dyn Feed>, complete: bool) {
        self.unfollow();
        self.feed = Some(feed);
        self.complete = complete;
    }

    // Whether changes below every indexed folder are followed, which makes periodic rescans moot.
    pub(crate) const fn follows_everything(&self) -> bool {
        self.complete
    }

    pub(crate) fn lose(&mut self) {
        self.pending.merge(Changes::lost());
    }

    // A job that could not start leaves the index behind the disk: while changes are followed,
    // no relist will catch up, so a full rescan is tried again once the gap has passed.
    pub(crate) fn refused(&mut self, now: Duration) {
        if self.feed.is_some() {
            self.lose();
            self.rescan_ready = self.rescan_ready.max(now.saturating_add(MIN_GAP));
        }
    }

    // The update that started last ended `took` later and is followed by a gap of twice that. Its
    // own duration counts, not when its result was seen: the window may hold the result back.
    pub(crate) fn relisted(&mut self, took: Duration) {
        self.ready = self.relisting.saturating_add(took.saturating_mul(3).max(MIN_GAP));
    }

    pub(crate) fn scanned(&mut self, now: Duration) {
        if let Some(began) = self.began.take() {
            let cost = now.saturating_sub(began).saturating_mul(2);
            self.rescan_ready = now.saturating_add(cost.max(MIN_GAP));
        }
        self.scanned = Some(now);
    }

    pub(crate) fn unfollow(&mut self) {
        self.began = None;
        self.complete = false;
        self.feed = None;
        self.pending = Changes::default();
        self.since = None;
    }

    pub(crate) fn wait(&mut self, now: Duration, scanning: bool) {
        self.collect(now);
        if scanning {
            let _began: &mut Duration = self.began.get_or_insert(now);
        }
    }
}
