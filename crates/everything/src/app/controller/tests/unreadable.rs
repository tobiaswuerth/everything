use core::time::Duration;
use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{Controller, names, settings, store_with, watched};
use crate::domain::index::NAMES_BUDGET;
use crate::test_support::{FakeWatcher, InlineSpawner, Locked, tree, write_file};

struct Watched {
    controller: Controller,
    locks: Vec<Locked>,
    tree: TempDir,
    watcher: FakeWatcher,
}

impl Watched {
    // The folders named in `locked` are locked before the first scan reads them.
    fn new(entries: &[&str], locked: &[&str]) -> Self {
        let tree = tree(entries);
        let root = tree.path().join("files");
        let locks = locked.iter().map(|name| Locked::new(&root.join(name))).collect();
        let watcher = FakeWatcher::default();
        let store = store_with(tree.path(), &settings(&root, ""));
        let indexer = watched(tree.path(), InlineSpawner, &watcher, NAMES_BUDGET);
        let mut controller = Controller::new(store, indexer);
        let _scanned = controller.poll(Duration::ZERO);
        Self { controller, locks, tree, watcher }
    }

    fn relisted(&mut self, folder: &Path, at: u64) {
        self.watcher.feed().changed(folder);
        for second in at..at.saturating_add(3) {
            let _wait = self.controller.poll(Duration::from_secs(second));
        }
    }

    fn root(&self) -> PathBuf {
        self.tree.path().join("files")
    }
}

fn shown(folders: &[&Path]) -> Vec<String> {
    folders.iter().map(|folder| folder.display().to_string()).collect()
}

#[test]
fn a_folder_that_became_readable_is_no_longer_counted_once_it_is_relisted() {
    let entries = ["files/locked/secret.txt", "files/other/hidden.txt"];
    let mut watched = Watched::new(&entries, &["locked", "other"]);
    let (locked, other) = (watched.root().join("locked"), watched.root().join("other"));
    assert_eq!(watched.controller.unreadable(), shown(&[&locked, &other]));
    drop(watched.locks.remove(0));
    write_file(&locked.join("new.txt"), b"");
    watched.relisted(&locked, 1);
    assert_eq!(watched.controller.unreadable(), shown(&[&other]));
    assert!(names(&watched.controller).contains(&"secret.txt".to_owned()));
}

#[test]
fn an_unreadable_folder_that_was_deleted_is_no_longer_counted() {
    let mut watched = Watched::new(&["files/a.txt", "files/locked/secret.txt"], &["locked"]);
    let locked = watched.root().join("locked");
    assert_eq!(watched.controller.unreadable(), shown(&[&locked]));
    watched.locks.clear();
    fs::remove_dir_all(&locked).expect("deleted");
    watched.relisted(&watched.root(), 1);
    assert_eq!(watched.controller.unreadable(), shown(&[]));
}

#[test]
fn an_unreadable_folder_stays_counted_while_it_and_the_folder_around_it_are_relisted() {
    let mut watched = Watched::new(&["files/a.txt", "files/locked/secret.txt"], &["locked"]);
    let (root, locked) = (watched.root(), watched.root().join("locked"));
    write_file(&root.join("b.txt"), b"");
    watched.relisted(&root, 1);
    assert!(names(&watched.controller).contains(&"b.txt".to_owned()));
    assert_eq!(watched.controller.unreadable(), shown(&[&locked]), "a folder beside the change");
    watched.relisted(&locked, 10);
    assert_eq!(watched.controller.unreadable(), shown(&[&locked]), "a folder read again in vain");
}
