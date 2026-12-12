use std::ffi::OsString;
use std::fs;
use std::io;

use super::{long_name, same_name};
use crate::test_support::{short_path, tree, verbatim, write_file};

fn named(text: &str) -> OsString {
    OsString::from(text)
}

#[test]
fn an_alias_becomes_the_name_it_stands_for_and_other_names_stay() {
    let dir = tree(&["data/Long Folder Name/x.txt", "data/b long file name.txt"]);
    let data = dir.path().join("data");
    let folder = data.join("Long Folder Name");
    let file = data.join("b long file name.txt");
    fs::hard_link(&file, data.join("a link listed first.txt")).expect("a second link");
    for long in [&folder, &file] {
        let alias = short_path(long);
        assert_ne!(&alias, long, "the temporary folder's volume makes 8.3 aliases");
        assert_eq!(long_name(&alias).ok(), long.file_name().map(OsString::from));
    }
    assert_eq!(long_name(&folder.join("x.txt")).ok(), Some(named("x.txt")));
    assert_eq!(long_name(&dir.path().join("DATA")).ok(), Some(named("data")), "as stored");
}

#[test]
fn names_ending_in_a_dot_stay_and_missing_paths_are_errors() {
    let dir = tree(&["data/a.txt"]);
    let dotted = dir.path().join("data").join("plain.");
    write_file(&verbatim(&dotted.join("b.txt")), b"b");
    assert_eq!(long_name(&dotted).ok(), Some(named("plain.")));
    let missing = long_name(&dir.path().join("missing")).expect_err("no such file");
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}

#[test]
fn names_are_one_where_the_file_system_takes_them_for_one() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let pairs = [
        ("A", "a", true),
        ("\u{c4}", "\u{e4}", true),
        ("\u{3a3}", "\u{3c3}", true),
        ("\u{1c4}", "\u{1c6}", true),
        ("\u{3a3}", "\u{3c2}", false),
        ("\u{3c2}", "\u{3c3}", false),
        ("\u{17f}", "s", false),
        ("\u{212a}", "k", false),
        ("\u{131}", "i", false),
        ("\u{df}", "ss", false),
        ("\u{1c5}", "\u{1c6}", false),
        ("\u{10400}", "\u{10428}", false),
    ];
    for (left, right, one) in pairs {
        assert_eq!(same_name(left, right), one, "{left} {right}");
        let made = dir.path().join(left);
        fs::create_dir_all(&made).expect("made");
        assert_eq!(dir.path().join(right).exists(), one, "the file system agrees: {left} {right}");
        fs::remove_dir(&made).expect("removed");
    }
    assert!(same_name("", "") && !same_name("a", "ab"));
}
