use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use super::{Doorbell, Wake};

#[test]
fn waking_runs_the_callback_of_every_copy_and_debug_names_it() {
    let count = Arc::new(AtomicUsize::new(0));
    let shared = Arc::clone(&count);
    let wake = Wake::new(move || {
        let _before = shared.fetch_add(1, Ordering::Relaxed);
    });
    let copy = wake.clone();
    wake.wake();
    copy.wake();
    assert_eq!(count.load(Ordering::Relaxed), 2);
    assert_eq!(format!("{wake:?} {copy:?}"), "Wake Wake");
}

#[test]
fn a_doorbell_wakes_once_until_it_is_answered() {
    let (signal, woken) = mpsc::channel();
    let bell = Doorbell::new(Wake::new(move || {
        let _: Option<()> = signal.send(()).ok();
    }));
    bell.ring();
    bell.ring();
    assert_eq!(woken.try_iter().count(), 1, "one wake for the burst");
    bell.answer();
    bell.ring();
    assert_eq!(woken.try_iter().count(), 1, "the next burst wakes again");
}
