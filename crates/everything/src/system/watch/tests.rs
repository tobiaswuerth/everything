use core::slice;
use core::time::Duration;
use std::fs::{self, File, FileTimes};
use std::os::windows::fs::{FileTimesExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{SystemTime, UNIX_EPOCH};

use notify::event::{CreateKind, EventKind, Flag, ModifyKind, RemoveKind, RenameMode};
use notify::{Error, Event};

use super::{Feed, NotifyWatcher, Watcher as _, change_of, long_form, unavailable};
use crate::domain::changes::Changes;
use crate::system::wake::Wake;
use crate::test_support::{junction, tree, write_file};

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
fn short_aliases_in_reported_paths_become_long_names() {
    let dir = tree(&["data/Long Folder Name/inner/x.txt", "data/a~b/y.txt"]);
    let data = dir.path().join("data");
    let day = |days: u64| UNIX_EPOCH + Duration::from_secs(1_700_000_000 + days * 86_400);
    set_times(&data.join("Long Folder Name"), day(1), day(2));
    set_times(&data.join("a~b"), day(3), day(4));
    junction(&data.join("ALIAS~7"), &data.join("Long Folder Name"));
    let reported = data.join("ALIAS~7").join("inner").join("x.txt");
    let long = data.join("Long Folder Name").join("inner").join("x.txt");
    assert_eq!(long_form(&reported), long, "an alias stands for the folder with its times");
    let tilde = data.join("a~b").join("y.txt");
    assert_eq!(long_form(&tilde), tilde, "a real name with a tilde stays");
    let gone = data.join("GONE~1").join("z.txt");
    assert_eq!(long_form(&gone), gone, "an alias that no longer exists stays");
    junction(&data.join("plain-link"), &data.join("a~b"));
    let linked = data.join("plain-link").join("y.txt");
    assert_eq!(long_form(&linked), linked, "only names with a tilde are looked up");
}

#[test]
fn an_alias_that_matches_two_folders_stays_as_reported() {
    let dir = tree(&["data/Long Folder Name/x.txt", "data/Twin/y.txt"]);
    let data = dir.path().join("data");
    let original = fs::metadata(data.join("Long Folder Name")).expect("exists");
    let (created, modified) =
        (original.created().expect("created"), original.modified().expect("modified"));
    set_times(&data.join("Twin"), created, modified);
    junction(&data.join("ALIAS~7"), &data.join("Long Folder Name"));
    let reported = data.join("ALIAS~7").join("x.txt");
    assert_eq!(long_form(&reported), reported);
}
