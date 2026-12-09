use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};

use super::Wake;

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
