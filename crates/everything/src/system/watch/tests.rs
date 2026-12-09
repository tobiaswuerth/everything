use core::slice;
use core::time::Duration;
use std::fs::{self, File, FileTimes};
use std::os::windows::fs::{FileTimesExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

use notify::event::{CreateKind, EventKind, Flag, ModifyKind, RemoveKind, RenameMode};
use notify::{Error, Event};

use super::{
    Feed, NotifyWatcher, Watcher as _, change_of, forward, is_alias, long_form, unavailable,
};
use crate::domain::changes::Changes;
use crate::system::wake::{Doorbell, Wake};
use crate::test_support::{junction, short_path, tree, write_file};

const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const PATIENCE: Duration = Duration::from_secs(5);

fn signalled() -> (Wake, Receiver<()>) {
    let (signal, signals) = mpsc::channel();
    let wake = Wake::new(move || {
        let _: Option<()> = signal.send(()).ok();
    });
    (wake, signals)
}

fn waited<F>(feed: &dyn Feed, woken: &Receiver<()>, seen: F) -> bool
where
    F: Fn(&Changes) -> bool,
{
    let mut all = Changes::default();
    while woken.recv_timeout(PATIENCE).is_ok() {
        all.merge(feed.drain());
        if seen(&all) {
            return true;
        }
    }
    false
}

fn listed(folder: &Path) -> impl Fn(&Changes) -> bool + '_ {
    move |changes| changes.folders().any(|changed| changed == folder)
}

#[test]
fn an_event_names_the_folders_whose_listings_changed() {
    let event = Event::new(EventKind::Any)
        .add_path(PathBuf::from("C:\\data\\docs\\a.txt"))
        .add_path(PathBuf::from("C:\\"));
    let changes = change_of(Ok(event), &[]);
    let folders: Vec<&Path> = changes.folders().collect();
    assert_eq!(folders, [Path::new("C:\\"), Path::new("C:\\data\\docs")]);
    assert!(!changes.arrived(Path::new("C:\\data\\docs\\a.txt")));
}

#[test]
fn created_and_renamed_in_folders_arrive_and_other_changes_only_name_their_folder() {
    let path = || PathBuf::from("C:\\data\\docs");
    let event = |kind| change_of(Ok(Event::new(kind).add_path(path())), &[]);
    let arrival = Changes::arrival(path());
    assert_eq!(event(EventKind::Create(CreateKind::Folder)), arrival);
    assert_eq!(event(EventKind::Create(CreateKind::Any)), arrival);
    assert_eq!(event(EventKind::Modify(ModifyKind::Name(RenameMode::To))), arrival);
    assert_eq!(event(EventKind::Modify(ModifyKind::Name(RenameMode::Any))), arrival);
    let listing = Changes::entry(&path());
    assert_eq!(event(EventKind::Create(CreateKind::File)), listing, "a file is read anew anyway");
    assert_eq!(event(EventKind::Modify(ModifyKind::Name(RenameMode::From))), listing);
    assert_eq!(event(EventKind::Modify(ModifyKind::Any)), listing);
    assert_eq!(event(EventKind::Remove(RemoveKind::Folder)), listing);
    assert_eq!(event(EventKind::Any), listing);
    let both = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path(PathBuf::from("C:\\data\\old"))
        .add_path(path());
    let moved = [Changes::arrival(PathBuf::from("C:\\data\\old")), arrival];
    assert_eq!(change_of(Ok(both), &[]), moved.into_iter().collect());
}

#[test]
fn a_burst_of_events_wakes_the_window_once() {
    let (sender, received) = mpsc::channel();
    let (wake, woken) = signalled();
    let bell = Doorbell::new(wake);
    let event = || Ok(Event::new(EventKind::Any).add_path(PathBuf::from("C:\\data\\a.txt")));
    for _event in 0..3_u8 {
        forward(&sender, &bell, &[], event());
    }
    assert_eq!(woken.try_iter().count(), 1, "one wake for the burst");
    assert_eq!(received.try_iter().count(), 3, "every change is passed on");
}

#[test]
fn an_overflow_or_a_watcher_error_asks_for_a_full_rescan() {
    let overflow = Event::new(EventKind::Any).set_flag(Flag::Rescan);
    assert_eq!(change_of(Ok(overflow), &[]), Changes::lost());
    assert_eq!(change_of(Err(Error::generic("buffer lost")), &[]), Changes::lost());
    assert_eq!(unavailable(Error::generic("no threads")), "live updates are off: no threads");
}

#[test]
fn a_folder_renamed_away_and_made_again_arrives_under_both_names() {
    let dir = tree(&["data/docs/a.txt"]);
    let root = dir.path().join("data");
    let (wake, woken) = signalled();
    let watching = NotifyWatcher::new(wake).watch(slice::from_ref(&root)).expect("watches");
    let (feed, _problems) = watching.into_parts();
    fs::rename(root.join("docs"), root.join("old")).expect("renamed");
    fs::create_dir_all(root.join("docs")).expect("made again");
    let (docs, old) = (root.join("docs"), root.join("old"));
    let both = |changes: &Changes| changes.arrived(&docs) && changes.arrived(&old);
    assert!(waited(feed.as_ref(), &woken, both), "both arrivals are reported");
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
    assert!(waited(feed.as_ref(), &woken, listed(&root.join("docs"))), "the change arrives");
}

#[test]
fn once_its_changes_are_taken_the_next_change_wakes_the_window_again() {
    let dir = tree(&["data/docs/"]);
    let root = dir.path().join("data");
    let (wake, woken) = signalled();
    let watching = NotifyWatcher::new(wake).watch(slice::from_ref(&root)).expect("watches");
    let (feed, _problems) = watching.into_parts();
    write_file(&root.join("docs").join("first.txt"), b"x");
    assert!(woken.recv_timeout(PATIENCE).is_ok(), "the first change wakes");
    let _taken = feed.drain();
    write_file(&root.join("docs").join("second.txt"), b"x");
    assert!(woken.recv_timeout(PATIENCE).is_ok(), "the next change wakes again");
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
    assert!(waited(feed.as_ref(), &woken, listed(&root)));
    assert!(format!("{feed:?}").contains("NotifyFeed"));
}

#[test]
fn a_change_to_a_watched_root_itself_asks_for_a_full_rescan() {
    let root = PathBuf::from("C:\\data");
    let removed = |path: PathBuf| Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(path);
    assert_eq!(change_of(Ok(removed(root.clone())), slice::from_ref(&root)), Changes::lost());
    let inside = root.join("docs");
    let changes = change_of(Ok(removed(inside.clone())), slice::from_ref(&root));
    assert_eq!(changes, Changes::entry(&inside));
}

#[test]
fn a_watched_root_that_is_deleted_asks_for_a_full_rescan() {
    let dir = tree(&["data/docs/a.txt"]);
    let root = dir.path().join("data");
    let (wake, woken) = signalled();
    let watching = NotifyWatcher::new(wake).watch(slice::from_ref(&root)).expect("watches");
    let (feed, _problems) = watching.into_parts();
    fs::remove_dir_all(&root).expect("deleted");
    assert!(waited(feed.as_ref(), &woken, Changes::was_lost), "the loss is reported");
}

fn alias_of(folder: &Path) -> PathBuf {
    let short = short_path(folder);
    let alias = folder.with_file_name(short.file_name().expect("a name"));
    assert_ne!(alias, folder, "the temporary folder's volume makes 8.3 aliases");
    alias
}

#[test]
fn short_aliases_in_reported_paths_become_long_names() {
    let dir = tree(&["data/Long Folder Name/inner/x.txt", "data/a~b/y.txt"]);
    let data = dir.path().join("data");
    let alias = alias_of(&data.join("Long Folder Name"));
    let reported = alias.join("inner").join("x.txt");
    let long = data.join("Long Folder Name").join("inner").join("x.txt");
    assert_eq!(long_form(&reported, slice::from_ref(&data)), long, "an alias names its folder");
    let tilde = data.join("a~b").join("y.txt");
    assert_eq!(long_form(&tilde, slice::from_ref(&data)), tilde, "a real name with a tilde stays");
    let gone = data.join("GONE~1").join("z.txt");
    let resolved = long_form(&gone, slice::from_ref(&data));
    assert_eq!(resolved, gone, "an alias that no longer exists stays");
    junction(&data.join("LINK~1"), &data.join("Long Folder Name"));
    let linked = data.join("LINK~1").join("x.txt");
    let kept = long_form(&linked, slice::from_ref(&data));
    assert_eq!(kept, linked, "a name listed as it is stays, even shaped like an alias");
}

fn set_times(folder: &Path, created: SystemTime, modified: SystemTime) {
    let handle: File = fs::OpenOptions::new()
        .write(true)
        .custom_flags(BACKUP_SEMANTICS)
        .open(folder)
        .expect("a folder handle");
    let times = FileTimes::new().set_created(created).set_modified(modified);
    handle.set_times(times).expect("times set");
}

#[test]
fn an_alias_is_told_apart_from_a_folder_created_at_the_same_moment() {
    let dir = tree(&["data/Long Folder Name/x.txt", "data/Twin/y.txt"]);
    let data = dir.path().join("data");
    let original = fs::metadata(data.join("Long Folder Name")).expect("exists");
    let (created, modified) =
        (original.created().expect("created"), original.modified().expect("modified"));
    set_times(&data.join("Twin"), created, modified);
    let reported = alias_of(&data.join("Long Folder Name")).join("x.txt");
    let long = data.join("Long Folder Name").join("x.txt");
    assert_eq!(long_form(&reported, slice::from_ref(&data)), long);
}

#[test]
fn a_watched_root_is_kept_as_configured_even_when_it_is_an_alias() {
    let dir = tree(&["data/Long Folder Name/inner/x.txt"]);
    let root = alias_of(&dir.path().join("data").join("Long Folder Name"));
    let reported = root.join("inner").join("x.txt");
    assert_eq!(long_form(&reported, slice::from_ref(&root)), reported);
    let outside = dir.path().join("elsewhere~1").join("x.txt");
    assert_eq!(long_form(&outside, slice::from_ref(&root)), outside, "outside every root");
}

#[test]
fn only_names_shaped_like_generated_aliases_count_as_aliases() {
    for alias in ["PROGRA~1", "LONGF~12.TXT", "AB~1", "LO1A2B~1", "A_B-C~1.X"] {
        assert!(is_alias(alias), "{alias}");
    }
    let names = ["~$Report.docx", "~WRL0001.tmp", "x~", ".~lock.x#", "progra~1", "LONGFOLD~1"];
    for name in names.into_iter().chain(["A~1.LONG", "~1", "AB~", "AB~X", "A B~1", "AB~1.T.X"]) {
        assert!(!is_alias(name), "{name}");
    }
}
