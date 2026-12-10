use alloc::sync::Arc;
use std::path::PathBuf;

use super::Scope;
use crate::domain::changes::Changes;
use crate::domain::index::{Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::index_of;

fn snapshot(entries: &[(&str, Meta)]) -> Snapshot {
    Snapshot::new(Arc::new(Catalog::new(index_of(entries))), NAMES_BUDGET)
}

fn owned(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|&path| path.to_owned()).collect()
}

#[test]
fn a_relisted_folder_replaces_what_was_unreadable_in_it_except_below_folders_it_kept() {
    let (dir, file) = (Meta::dir(0), Meta::file(0, 0));
    let shared = [("R", dir), ("R\\kept", dir), ("R\\moved", dir), ("R\\note", file)];
    let before = snapshot(&[shared.as_slice(), &[("R\\gone", dir)]].concat());
    let after = snapshot(&[shared.as_slice(), &[("R\\new", dir)]].concat());
    let mut changes = Changes::listing(PathBuf::from("R"));
    changes.merge(Changes::arrival(PathBuf::from("R\\moved")));
    let previous = owned(&[
        "R",
        "R\\gone\\x",
        "R\\kept\\deep",
        "R\\moved\\deep",
        "R\\new\\deep",
        "R\\note",
        "S\\elsewhere",
    ]);
    let found = owned(&["R\\a-found", "R\\new\\deep"]);
    let refreshed = Scope::new(&before, &after, &changes).refreshed(&previous, found);
    let kept = ["R\\a-found", "R\\kept\\deep", "R\\new\\deep", "S\\elsewhere"];
    assert_eq!(refreshed, owned(&kept));
}

#[test]
fn a_changed_folder_that_the_index_does_not_hold_was_not_relisted() {
    let before = snapshot(&[("R", Meta::dir(0))]);
    let changes = Changes::listing(PathBuf::from("R\\skipped\\deeper"));
    let previous = owned(&["R\\file.txt"]);
    let refreshed = Scope::new(&before, &before, &changes).refreshed(&previous, Vec::new());
    assert_eq!(refreshed, previous);
}

#[test]
fn what_was_unreadable_below_a_folder_that_no_longer_exists_is_dropped() {
    let (dir, file) = (Meta::dir(0), Meta::file(0, 0));
    let before = snapshot(&[("R", dir), ("R\\sub", dir), ("R\\sub\\x", file)]);
    let after = snapshot(&[("S", dir)]);
    let changes = Changes::listing(PathBuf::from("R"));
    let previous = owned(&["R\\sub\\x", "S\\y"]);
    let refreshed = Scope::new(&before, &after, &changes).refreshed(&previous, Vec::new());
    assert_eq!(refreshed, owned(&["S\\y"]));
}
