use core::slice;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::os::windows::ffi::OsStringExt as _;
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use super::{Removal, Remover as _, ShellRemover};
use crate::test_support::{tree, verbatim, write_file};

// Where the Recycle Bin keeps an item: its $I file names the original path, its $R twin holds it.
fn binned(original: &Path) -> Option<(PathBuf, PathBuf)> {
    let bin = original.ancestors().last()?.join("$Recycle.Bin");
    let mut items = fs::read_dir(bin).into_iter().flatten().flatten().flat_map(|user| {
        fs::read_dir(user.path()).into_iter().flatten().flatten().map(|item| item.path())
    });
    let tail = original.iter().rev().take(2).collect::<Vec<_>>();
    let info = items.find(|item| {
        let named = item.file_name().is_some_and(|name| name.to_string_lossy().starts_with("$I"));
        let place = recorded(item).unwrap_or_default();
        named && place.iter().rev().take(2).eq(tail.iter().copied())
    })?;
    let name = info.file_name()?.to_string_lossy().replacen("$I", "$R", 1);
    Some((info.clone(), info.with_file_name(name)))
}

// The original path in an $I file of Windows 10 and later: from byte 28, in UTF-16 up to a NUL.
fn recorded(info: &Path) -> Option<PathBuf> {
    let bytes = fs::read(info).ok()?;
    let (pairs, _odd) = bytes.get(28..)?.as_chunks::<2>();
    let units: Vec<u16> =
        pairs.iter().map(|&pair| u16::from_le_bytes(pair)).take_while(|&unit| unit != 0).collect();
    Some(PathBuf::from(OsString::from_wide(&units)))
}

#[test]
fn an_empty_list_deletes_nothing() {
    ShellRemover.remove(&[], Removal::Permanent).expect("nothing to do");
}

#[test]
fn a_folder_deleted_for_good_takes_what_it_holds_along_and_nothing_else() {
    let dir = tree(&[
        "data/docs/Report.txt",
        "data/docs/old/draft.txt",
        "data/notes.txt",
        "data/song.mp3",
    ]);
    let data = dir.path().join("data");
    let gone = [data.join("docs"), data.join("notes.txt")];
    ShellRemover.remove(&gone, Removal::Permanent).expect("deleted");
    let left: Vec<_> =
        fs::read_dir(&data).expect("listed").flatten().map(|entry| entry.file_name()).collect();
    assert_eq!(left, ["song.mp3"]);
}

#[test]
fn what_could_not_be_deleted_is_counted_in_the_error() {
    let dir = tree(&["data/open.txt", "data/closed.txt"]);
    let data = dir.path().join("data");
    let (open, closed) = (data.join("open.txt"), data.join("closed.txt"));
    let held = OpenOptions::new().read(true).share_mode(0).open(&open).expect("held open");
    let outcome = ShellRemover.remove(&[closed.clone(), open.clone()], Removal::Permanent);
    let message = outcome.expect_err("the open file stays").to_string();
    assert!(message.starts_with("1 of 2 items were not deleted"), "{message}");
    assert!(!closed.exists() && open.exists());
    drop(held);
}

// Owner decision 2026-12-10 (issue #16): this test moves one temporary file of its own to the
// user's Recycle Bin, checks that it arrived there, and then deletes exactly that item from the bin.
#[test]
fn a_file_moved_to_the_recycle_bin_arrives_there_and_only_it_is_taken_out_again() {
    let dir = tree(&["recycle-me.txt"]);
    let file = dir.path().join("recycle-me.txt");
    ShellRemover.remove(slice::from_ref(&file), Removal::Recycle).expect("recycled");
    assert!(!file.exists());
    let (info, content) = binned(&file).expect("the file is in the Recycle Bin");
    assert!(content.is_file(), "{}", content.display());
    fs::remove_file(&content).expect("taken out of the Recycle Bin");
    fs::remove_file(&info).expect("its record too");
}

// Windows drops a final dot or space from each name, so the shell would read `dot.` as its sibling
// `dot`; it expands wildcards, and it completes a path without a root from the current folder.
#[test]
fn a_path_the_shell_would_read_as_another_is_left_alone_and_counted() {
    let dir = tree(&[
        "data/dot",
        "data/space",
        "data/a.txt",
        "data/b.txt",
        "data/c.txt",
        "data/d.txt",
        "data/e.txt",
    ]);
    let data = dir.path().join("data");
    write_file(&verbatim(&data.join("dot.")), b"dotted");
    write_file(&verbatim(&data.join("space ")), b"spaced");
    let folder = data.display();
    let asked = [
        data.join("a.txt"),
        data.join("dot."),
        data.join("space "),
        data.join("*.txt"),
        PathBuf::from("no-such-entry.txt"),
        PathBuf::from("C:no-such-entry.txt"),
        PathBuf::from(format!(r"{folder}\sub\..\c.txt")),
        PathBuf::from(format!(r"{folder}\.\d.txt")),
        PathBuf::from(format!("{folder}/e.txt")),
    ];
    let outcome = ShellRemover.remove(&asked, Removal::Permanent);
    let message = outcome.expect_err("eight are left alone").to_string();
    assert!(message.starts_with("8 of 9 items were not deleted"), "{message}");
    assert!(message.contains("8 could not be named to the shell exactly"), "{message}");
    let mut left: Vec<String> = fs::read_dir(&data)
        .expect("listed")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["b.txt", "c.txt", "d.txt", "dot", "dot.", "e.txt", "space", "space "]);
}
