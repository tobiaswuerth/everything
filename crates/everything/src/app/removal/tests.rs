use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::path::PathBuf;

use super::Removals;
use crate::system::remove::Removal;
use crate::system::wake::Wake;
use crate::test_support::{FailingSpawner, HeldSpawner, InlineSpawner, RecordingRemover};

fn unwoken() -> Wake {
    Wake::new(|| {})
}

fn paths() -> Vec<PathBuf> {
    vec![PathBuf::from(r"D:\data\a.txt"), PathBuf::from(r"D:\data\docs")]
}

#[test]
fn a_removal_runs_away_from_the_window_and_reports_how_it_went() {
    let (held, remover) = (HeldSpawner::default(), RecordingRemover::default());
    let removals = Removals::new(Arc::new(remover.clone()), Box::new(held.clone()), unwoken());
    removals.start(paths(), Removal::Recycle).expect("started");
    assert_eq!(removals.finished(), None, "not run yet");
    held.run_all();
    assert_eq!(removals.finished(), Some((Removal::Recycle, 2, Ok(()))));
    assert_eq!(remover.calls(), [r"Recycle D:\data\a.txt", r"Recycle D:\data\docs"]);
    assert_eq!(removals.finished(), None, "told once");
}

#[test]
fn a_finished_removal_wakes_the_window_once_its_answer_waits() {
    let (held, woken) = (HeldSpawner::default(), Arc::new(AtomicUsize::new(0)));
    let counted = Arc::clone(&woken);
    let wake = Wake::new(move || {
        let _before = counted.fetch_add(1, Ordering::SeqCst);
    });
    let removals =
        Removals::new(Arc::new(RecordingRemover::default()), Box::new(held.clone()), wake);
    removals.start(paths(), Removal::Recycle).expect("started");
    assert_eq!(woken.load(Ordering::SeqCst), 0, "not before it ran");
    held.run_all();
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    assert_eq!(removals.finished(), Some((Removal::Recycle, 2, Ok(()))));
}

#[test]
fn a_removal_that_left_items_behind_says_what_the_remover_said() {
    let removals =
        Removals::new(Arc::new(RecordingRemover::failing()), Box::new(InlineSpawner), unwoken());
    removals.start(paths(), Removal::Permanent).expect("started");
    let said = "1 of 2 items were not deleted".to_owned();
    assert_eq!(removals.finished(), Some((Removal::Permanent, 2, Err(said))));
}

#[test]
fn a_removal_that_cannot_start_is_an_error() {
    let removals =
        Removals::new(Arc::new(RecordingRemover::default()), Box::new(FailingSpawner), unwoken());
    let refused = removals.start(paths(), Removal::Recycle);
    assert_eq!(refused, Err("could not start deleting: no threads left".to_owned()));
}
