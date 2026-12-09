use alloc::collections::BTreeSet;
use core::slice;
use core::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use notify::event::{EventKind, Flag};
use notify::{Error, Event};

use super::{Change, Feed, NotifyWatcher, Watcher as _, change_of, drained, unavailable};
use crate::system::wake::Wake;
use crate::test_support::{tree, write_file};

const PATIENCE: Duration = Duration::from_secs(10);

fn signalled() -> (Wake, Receiver<()>) {
    let (signal, signals) = mpsc::channel();
    let wake = Wake::new(move || {
        let _: Option<()> = signal.send(()).ok();
    });
    (wake, signals)
}

fn waited(feed: &dyn Feed, woken: &Receiver<()>, wanted: &Path) -> bool {
    (0..100).any(|_| woken.recv_timeout(PATIENCE).is_ok() && feed.drain().0.contains(wanted))
}

#[test]
fn an_event_names_the_folder_whose_listing_changed() {
    let event = Event::new(EventKind::Any)
        .add_path(PathBuf::from("C:\\data\\docs\\a.txt"))
        .add_path(PathBuf::from("C:\\"));
    let folders = match change_of(Ok(event)) {
        Change::Folders(folders) => folders,
        Change::Overflow => Vec::new(),
    };
    assert_eq!(folders, [PathBuf::from("C:\\data\\docs"), PathBuf::from("C:\\")]);
}

#[test]
fn an_overflow_or_a_watcher_error_asks_for_a_full_rescan() {
    let overflow = Event::new(EventKind::Any).set_flag(Flag::Rescan);
    assert!(matches!(change_of(Ok(overflow)), Change::Overflow));
    assert!(matches!(change_of(Err(Error::generic("buffer lost"))), Change::Overflow));
    let changes = drained([
        Change::Folders(vec![PathBuf::from("C:\\a")]),
        Change::Overflow,
        Change::Folders(vec![PathBuf::from("C:\\a"), PathBuf::from("C:\\b")]),
    ]);
    let (folders, overflowed) = changes;
    assert_eq!(
        folders.into_iter().collect::<Vec<_>>(),
        [PathBuf::from("C:\\a"), PathBuf::from("C:\\b")]
    );
    assert!(overflowed);
    assert_eq!(drained([]), (BTreeSet::new(), false));
    assert_eq!(unavailable(Error::generic("no threads")), "live updates are off: no threads");
}

#[test]
fn files_created_below_a_watched_root_are_reported_by_folder() {
    let dir = tree(&["data/docs/"]);
    let root = dir.path().join("data");
    let (wake, woken) = signalled();
    let watching = NotifyWatcher::new(wake).watch(slice::from_ref(&root)).expect("watches");
    let (feed, problems) = watching.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    write_file(&root.join("docs").join("new.txt"), b"x");
    assert!(waited(feed.as_ref(), &woken, &root.join("docs")), "the change arrives");
}

#[test]
fn a_root_that_cannot_be_watched_is_reported_and_the_others_are_still_watched() {
    let dir = tree(&["data/"]);
    let missing = dir.path().join("missing");
    let root = dir.path().join("data");
    let (wake, woken) = signalled();
    let watching =
        NotifyWatcher::new(wake).watch(&[missing.clone(), root.clone()]).expect("watches");
    let (feed, problems) = watching.into_parts();
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with(&format!("live updates are off for {}: ", missing.display())));
    write_file(&root.join("late.txt"), b"x");
    assert!(waited(feed.as_ref(), &woken, &root));
    assert!(format!("{feed:?}").contains("NotifyFeed"));
}
