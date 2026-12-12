use std::fs;

use super::{Key, Values as _, app_hive, deleted_key, set_binary};
use crate::test_support::write_file;

const SUBKEY: &str = r"Software\everything-test";
// Windows' error for a key deleted while it is open.
const KEY_DELETED: i32 = 1018;

fn hive(dir: &tempfile::TempDir) -> Key {
    app_hive(&dir.path().join("hive")).expect("a hive of its own")
}

#[test]
fn a_string_reads_back_whole_whatever_its_length_and_script() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let key = hive(&dir);
    let long = "long ".repeat(200);
    for text in ["", "short", "\u{fc}n\u{ef}c\u{f6}d\u{e9} \u{6587}\u{5b57} \u{1f600}", &long] {
        key.set_string(SUBKEY, "value", text).expect("writes");
        assert_eq!(key.string(SUBKEY, "value").expect("reads").as_deref(), Some(text));
    }
}

#[test]
fn a_missing_value_or_key_reads_as_nothing_and_deletes_quietly() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let key = hive(&dir);
    key.set_string(SUBKEY, "kept", "here").expect("writes");
    assert_eq!(key.string(SUBKEY, "absent").expect("reads"), None);
    assert_eq!(key.binary(r"Software\nowhere", "absent").expect("reads"), None);
    key.delete(SUBKEY, "absent").expect("nothing to delete");
    key.delete(r"Software\nowhere", "absent").expect("no key to delete from");
    key.delete(SUBKEY, "kept").expect("deletes");
    assert_eq!(key.string(SUBKEY, "kept").expect("reads"), None);
}

#[test]
fn bytes_read_back_and_a_value_of_the_other_kind_reads_as_none() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let key = hive(&dir);
    set_binary(&key, SUBKEY, "bytes", &[3, 0, 1]).expect("writes");
    key.set_string(SUBKEY, "text", "words").expect("writes");
    assert_eq!(key.binary(SUBKEY, "bytes").expect("reads"), Some(vec![3, 0, 1]));
    assert_eq!(key.string(SUBKEY, "bytes").expect("reads"), None, "bytes are no text");
    assert_eq!(key.binary(SUBKEY, "text").expect("reads"), None, "text is no bytes");
    key.set_string(SUBKEY, "bytes", "now text").expect("replaces");
    assert_eq!(key.string(SUBKEY, "bytes").expect("reads").as_deref(), Some("now text"));
}

#[test]
fn a_file_that_holds_no_hive_is_not_loaded() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let file = dir.path().join("notes.txt");
    write_file(&file, b"not a hive");
    drop(app_hive(&file).expect_err("no hive"));
}

#[test]
fn a_key_deleted_while_open_refuses_reads_writes_and_deletes() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let key = hive(&dir);
    let gone = deleted_key(&key, r"Software\gone").expect("deletes");
    for subkey in ["", "Run"] {
        let outcomes = [
            gone.string(subkey, "value").map(drop),
            gone.binary(subkey, "value").map(drop),
            gone.set_string(subkey, "value", "x"),
            gone.delete(subkey, "value"),
        ];
        for outcome in outcomes {
            assert_eq!(outcome.expect_err("refused").raw_os_error(), Some(KEY_DELETED), "{subkey}");
        }
    }
}

#[test]
fn a_hive_is_let_go_once_its_keys_are_closed() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let file = dir.path().join("hive");
    let key = app_hive(&file).expect("a hive of its own");
    key.set_string(SUBKEY, "value", "kept").expect("writes");
    drop(fs::remove_file(&file).expect_err("Windows holds the file while a key is open"));
    drop(key);
    fs::remove_file(&file).expect("let go once its last key is closed");
}
