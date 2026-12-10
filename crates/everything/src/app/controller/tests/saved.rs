use std::fs;
use std::path::Path;

use super::{Controller, cache, indexer, names, notes, polled, settings, store_with};
use crate::domain::index::{IndexBuilder, Meta, NAMES_BUDGET};
use crate::system::store::SettingsStore;
use crate::test_support::{HeldSpawner, InlineSpawner, tree, write_file};

fn scanned_once(data: &Path, root: &Path) -> SettingsStore {
    let store = store_with(data, &settings(root, ""));
    let mut first = Controller::new(store.clone(), indexer(data, InlineSpawner, NAMES_BUDGET));
    polled(&mut first);
    fs::remove_file(root.join("old.txt")).expect("removed after the first run");
    write_file(&root.join("new.txt"), b"");
    store
}

fn listed(root: &Path, file: &str) -> [String; 2] {
    [root.display().to_string(), file.to_owned()]
}

#[test]
fn a_saved_index_is_listed_until_the_scan_replaces_it_and_saves_it_again() {
    let data = tree(&["files/old.txt"]);
    let root = data.path().join("files");
    let store = scanned_once(data.path(), &root);
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), listed(&root, "old.txt"));
    assert_eq!(controller.indexer().scanned(), Some(0));
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), listed(&root, "new.txt"));
    assert!(!controller.indexer().busy());
    let key = settings(&root, "").scan_key();
    let saved = cache(data.path()).load(&key, NAMES_BUDGET).expect("loads").expect("saved");
    let (index, _) = saved.into_parts();
    assert!(index.ids().any(|id| index.name(id) == "new.txt"));
}

#[test]
fn a_saved_index_that_arrives_after_the_scan_is_ignored() {
    let data = tree(&["files/old.txt"]);
    let root = data.path().join("files");
    let store = scanned_once(data.path(), &root);
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    spawner.run(1);
    polled(&mut controller);
    assert!(controller.indexer().busy(), "the load job is still running");
    assert_eq!(controller.indexer().scanned(), None);
    let mut stale = IndexBuilder::new(NAMES_BUDGET);
    let top = stale.push(None, &root.display().to_string(), Meta::dir(0)).expect("fits");
    let _old = stale.push(Some(top), "stale.txt", Meta::file(0, 0)).expect("fits");
    let key = settings(&root, "").scan_key();
    cache(data.path()).save(&key, &stale.finish(), &[]).expect("an older index");
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), listed(&root, "new.txt"));
    assert!(!controller.indexer().busy());
}

#[test]
fn a_saved_index_for_other_settings_is_ignored() {
    let data = tree(&["files/old.txt"]);
    let root = data.path().join("files");
    let store = scanned_once(data.path(), &root);
    store.save(&settings(&root, ""), &settings(&root, "*.log")).expect("saves");
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(names(&controller), Vec::<String>::new());
    assert_eq!(notes(&controller), Vec::<&str>::new());
}

#[test]
fn a_damaged_saved_index_is_reported_until_the_scan_has_rebuilt_it() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    write_file(&data.path().join("appdata").join("index.bin"), b"garbage");
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    spawner.run(0);
    polled(&mut controller);
    let message = notes(&controller).join(" | ");
    assert!(message.starts_with("the saved index was not used, the scan rebuilds it: "));
    assert!(message.contains("is damaged"), "{message}");
    spawner.run_all();
    polled(&mut controller);
    assert_eq!(notes(&controller), Vec::<&str>::new(), "rebuilt and saved");
    assert_eq!(names(&controller), listed(&root, "a.txt"));
    let key = settings(&root, "").scan_key();
    assert!(cache(data.path()).load(&key, NAMES_BUDGET).expect("rebuilt").is_some());
}

#[test]
fn an_index_that_cannot_be_saved_is_reported_until_a_scan_saves_it() {
    let data = tree(&["files/a.txt"]);
    let root = data.path().join("files");
    let store = store_with(data.path(), &settings(&root, ""));
    let blocked = data.path().join("appdata").join("index.bin");
    fs::create_dir_all(&blocked).expect("blocked");
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    spawner.run_all();
    polled(&mut controller);
    let message = notes(&controller).join(" | ");
    assert!(message.starts_with("the index could not be saved: could not access "), "{message}");
    assert_eq!(names(&controller), listed(&root, "a.txt"));
    fs::remove_dir(&blocked).expect("unblocked");
    controller.rescan();
    polled(&mut controller);
    assert_eq!(notes(&controller).len(), 1, "still true while the rescan runs");
    spawner.run_all();
    polled(&mut controller);
    assert_eq!(notes(&controller), Vec::<&str>::new());
}

#[test]
fn a_saved_index_problem_that_arrives_after_the_scan_is_ignored() {
    let data = tree(&["files/a.txt"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let spawner = HeldSpawner::default();
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    spawner.run(1);
    polled(&mut controller);
    write_file(&data.path().join("appdata").join("index.bin"), b"garbage");
    spawner.run(0);
    polled(&mut controller);
    assert_eq!(notes(&controller), Vec::<&str>::new());
}
