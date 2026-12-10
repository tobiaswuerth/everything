use core::iter;
use std::io;
use std::path::{Path, PathBuf};

use super::{random_suffix, resolve};
use crate::test_support::{Locked, write_file, write_tree};

const MARKER: &str = ".everything-index";

fn suffixes(values: &[&str]) -> impl FnMut() -> String + use<> {
    let mut queue: Vec<String> = values.iter().rev().map(|&value| value.to_owned()).collect();
    move || queue.pop().expect("the test supplies enough suffixes")
}

fn resolved(appdata: &Path, values: &[&str]) -> io::Result<PathBuf> {
    resolve(appdata, &mut suffixes(values))
}

fn marked(dir: &Path) -> bool {
    dir.join(MARKER).is_file()
}

#[test]
fn the_first_start_creates_and_marks_the_folder() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let dir = resolved(appdata.path(), &[]).expect("resolves");
    assert_eq!(dir, appdata.path().join("everything-index"));
    assert!(marked(&dir));
}

#[test]
fn later_starts_reuse_the_marked_folder() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let first = resolved(appdata.path(), &[]).expect("resolves");
    write_tree(&first, &["settings.toml"]);
    assert_eq!(resolved(appdata.path(), &[]).expect("resolves again"), first);
    assert!(first.join("settings.toml").is_file());
}

#[test]
fn an_empty_folder_of_that_name_is_adopted() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    write_tree(appdata.path(), &["everything-index/"]);
    let dir = resolved(appdata.path(), &[]).expect("resolves");
    assert_eq!(dir, appdata.path().join("everything-index"));
    assert!(marked(&dir));
}

#[test]
fn a_foreign_folder_is_left_alone_and_a_suffixed_one_is_used_from_then_on() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    write_tree(appdata.path(), &["everything-index/theirs.txt", "everything-index-a1"]);
    let dir = resolved(appdata.path(), &["a1", "b2"]).expect("resolves");
    assert_eq!(dir, appdata.path().join("everything-index-b2"));
    assert!(marked(&dir));
    assert!(!marked(&appdata.path().join("everything-index")));
    assert!(appdata.path().join("everything-index-a1").is_file());
    assert_eq!(resolved(appdata.path(), &[]).expect("found again"), dir);
}

#[test]
fn the_unsuffixed_folder_wins_then_the_first_by_name() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let names =
        ["everything-index-b/", "everything-index-a/", "everything-index-a/.everything-index"];
    write_tree(appdata.path(), &names);
    write_tree(
        appdata.path(),
        &[
            "everything-index-b/.everything-index",
            "aaa/.everything-index",
            "unrelated/.everything-index",
        ],
    );
    assert_eq!(
        resolved(appdata.path(), &[]).expect("resolves"),
        appdata.path().join("everything-index-a")
    );
    write_tree(appdata.path(), &["everything-index/.everything-index"]);
    assert_eq!(
        resolved(appdata.path(), &[]).expect("resolves"),
        appdata.path().join("everything-index")
    );
}

#[test]
fn giving_up_after_many_taken_names_is_an_error() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    write_tree(appdata.path(), &["everything-index/theirs.txt", "everything-index-x/theirs.txt"]);
    let error = resolve(appdata.path(), &mut || "x".to_owned()).expect_err("every name is taken");
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert!(error.to_string().contains("everything-index"), "{error}");
}

#[test]
fn an_unusable_appdata_folder_is_an_error() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let file = appdata.path().join("not-a-folder");
    write_file(&file, b"");
    drop(resolved(&file, &["a"]).expect_err("a file is no folder"));
    drop(resolved(&appdata.path().join("missing"), &["a"]).expect_err("missing folder"));
}

#[test]
fn random_suffixes_are_short_hex_and_vary() {
    let first = random_suffix();
    assert_eq!(first.len(), 8);
    assert!(
        first
            .chars()
            .all(|character| character.is_ascii_hexdigit() && !character.is_ascii_uppercase())
    );
    assert!(iter::repeat_with(random_suffix).take(8).any(|other| other != first));
}

#[test]
fn a_folder_that_cannot_be_marked_or_made_is_an_error() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    write_tree(appdata.path(), &["everything-index/"]);
    let no_files = Locked::denying(&appdata.path().join("everything-index"), "(WD)");
    let unmarked = resolved(appdata.path(), &[]).expect_err("the marker cannot be written");
    drop(no_files);
    assert_eq!(unmarked.kind(), io::ErrorKind::PermissionDenied);
    let other = tempfile::tempdir().expect("temporary folder");
    let no_folders = Locked::denying(other.path(), "(AD)");
    let unmade = resolved(other.path(), &[]).expect_err("the folder cannot be made");
    drop(no_folders);
    assert_eq!(unmade.kind(), io::ErrorKind::PermissionDenied);
    let taken = tempfile::tempdir().expect("temporary folder");
    write_tree(taken.path(), &["everything-index/theirs.txt"]);
    let no_more = Locked::denying(taken.path(), "(AD)");
    let unsuffixed = resolved(taken.path(), &["a"]).expect_err("no suffixed folder can be made");
    drop(no_more);
    assert_eq!(unsuffixed.kind(), io::ErrorKind::PermissionDenied);
}
