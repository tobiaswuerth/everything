use alloc::collections::BTreeSet;
use core::mem;
use core::time::Duration;
use std::path::PathBuf;

use crate::system::watch::Feed;

#[cfg(test)]
mod tests;

const MIN_GAP: Duration = Duration::from_secs(2);
const QUIET: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Due {
    Idle,
    Relist(Vec<PathBuf>),
    Rescan,
    Wait(Duration),
}

#[derive(Debug, Default)]
pub(crate) struct Live {
    complete: bool,
    feed: Option<Box<dyn Feed>>,
    overflowed: bool,
    pending: BTreeSet<PathBuf>,
    ready: Duration,
    relisting: Option<Duration>,
    scanned: Option<Duration>,
    since: Option<Duration>,
}

impl Live {
    fn collect(&mut self, now: Duration) {
        let Some(feed) = self.feed.as_ref() else { return };
        let (folders, overflowed) = feed.drain();
        self.overflowed = self.overflowed || overflowed;
        if !folders.is_empty() {
            let _first: &mut Duration = self.since.get_or_insert(now);
        }
        self.pending.extend(folders);
    }

    pub(crate) fn due(&mut self, now: Duration, interval: Option<Duration>) -> Due {
        self.collect(now);
        self.pace(now);
        let fallback = interval.filter(|_| !self.complete);
        let periodic =
            self.scanned.zip(fallback).map(|(scanned, every)| scanned.saturating_add(every));
        if mem::take(&mut self.overflowed) || periodic.is_some_and(|due| now >= due) {
            self.scanned = Some(now);
            self.pending.clear();
            self.since = None;
            return Due::Rescan;
        }
        let relist = self.since.map(|since| since.saturating_add(QUIET).max(self.ready));
        if relist.is_some_and(|due| now >= due) {
            self.since = None;
            self.relisting = Some(now);
            return Due::Relist(mem::take(&mut self.pending).into_iter().collect());
        }
        let next = periodic.into_iter().chain(relist).min();
        next.map_or(Due::Idle, |due| Due::Wait(due.saturating_sub(now)))
    }

    pub(crate) fn follow(&mut self, feed: Box<dyn Feed>, complete: bool) {
        self.unfollow();
        self.feed = Some(feed);
        self.complete = complete;
    }

    fn pace(&mut self, now: Duration) {
        if let Some(started) = self.relisting.take() {
            let cost = now.saturating_sub(started).saturating_mul(2);
            self.ready = started.saturating_add(MIN_GAP).max(now.saturating_add(cost));
        }
    }

    pub(crate) const fn scanned(&mut self, now: Duration) {
        self.scanned = Some(now);
    }

    pub(crate) fn unfollow(&mut self) {
        self.complete = false;
        self.feed = None;
        self.overflowed = false;
        self.pending.clear();
        self.since = None;
    }
}
