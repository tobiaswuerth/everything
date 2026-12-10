use std::fs;
use std::os::windows::fs::OpenOptionsExt as _;

use super::stage;
use crate::test_support::write_file;

#[test]
fn only_tracked_files_that_exist_are_staged_with_their_folders() {
    let root = tempfile::tempdir().expect("temporary folder");
    write_file(&root.path().join("src/lib.rs"), b"key");
    write_file(&root.path().join("README.md"), b"text");
    write_file(&root.path().join("target/debug/leftover.txt"), b"untracked");
    let staging = tempfile::tempdir().expect("temporary folder");
    let listing = "README.md\0src/lib.rs\0deleted.rs\0";
    assert_eq!(stage(listing, root.path(), staging.path()), Ok(()));
    assert_eq!(fs::read(staging.path().join("src/lib.rs")).expect("staged"), b"key");
    assert_eq!(fs::read(staging.path().join("README.md")).expect("staged"), b"text");
    assert!(!staging.path().join("deleted.rs").exists());
    assert!(!staging.path().join("target").exists());
    assert_eq!(stage("", root.path(), staging.path()), Ok(()));
}

#[test]
fn a_file_that_cannot_be_staged_is_an_error() {
    let root = tempfile::tempdir().expect("temporary folder");
    write_file(&root.path().join("src/lib.rs"), b"key");
    let staging = tempfile::tempdir().expect("temporary folder");
    write_file(&staging.path().join("src"), b"blocks the folder");
    let outcome = stage("src/lib.rs", root.path(), staging.path());
    assert!(
        outcome.is_err_and(|error| error.starts_with("could not stage src/lib.rs for the secret scan")),
    );
}

#[test]
fn a_file_that_cannot_be_copied_is_an_error() {
    let root = tempfile::tempdir().expect("temporary folder");
    let locked = root.path().join("key.txt");
    write_file(&locked, b"key");
    let _held = fs::OpenOptions::new().read(true).share_mode(0).open(&locked).expect("lock");
    let staging = tempfile::tempdir().expect("temporary folder");
    let outcome = stage("key.txt", root.path(), staging.path());
    assert!(
        outcome
            .is_err_and(|error| error.starts_with("could not stage key.txt for the secret scan"))
    );
}
