use core::slice;
use std::fs;
use std::path::{Path, PathBuf};

use super::super::tests::{relative, rules, run};
use super::super::{Progress, ScanError, ScanReport};
use super::{folder_path, relist};
use crate::domain::filter::ExcludeRules;
use crate::domain::index::{Index, IndexBuilder, MAX_NAME_BYTES, Meta};
use crate::domain::merge::merged;
use crate::test_support::{hidden, tree, write_file};

fn listing(index: Index, root: &Path) -> Vec<(String, Meta)> {
    relative(ScanReport::new(index, Vec::new()), root).0
}

fn updated(old: &Index, changed: &[PathBuf], rules: &ExcludeRules) -> Index {
    let relisted =
        relist(old, changed, rules, &Progress::default(), MAX_NAME_BYTES).expect("relists");
    merged(old, relisted, MAX_NAME_BYTES).expect("fits").0
}

fn junction(link: &Path, target: &Path) {
    let made = hidden("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output();
    assert!(made.is_ok_and(|output| output.status.success()), "junction created");
}

#[test]
fn relisting_the_changed_folders_gives_what_a_new_scan_gives() {
    let dir = tree(&[
        "data/docs/a.txt",
        "data/docs/old/deep.txt",
        "data/music/song.mp3",
        "data/keep/k.txt",
    ]);
    let root = dir.path().join("data");
    let rules = rules(&[".venv"], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::remove_dir_all(root.join("docs").join("old")).expect("removed");
    write_file(&root.join("docs").join("b.txt"), b"bb");
    write_file(&root.join("docs").join("a.txt"), b"longer now");
    write_file(&root.join("music").join("new").join("inner").join("x.txt"), b"x");
    write_file(&root.join("music").join("new").join(".venv").join("lib.py"), b"skipped");
    fs::remove_file(root.join("music").join("song.mp3")).expect("removed");
    junction(&root.join("music").join("link"), &root.join("keep"));
    let changed =
        [root.join("docs"), root.join("music"), root.join("music").join("new").join("inner")];
    let index = updated(&old, &changed, &rules);
    assert_eq!(listing(index, &root), relative(run(slice::from_ref(&root), &rules), &root).0);
}

#[test]
fn changes_in_excluded_folders_or_outside_every_root_relist_nothing() {
    let dir = tree(&["data/a.txt", "data/.venv/lib/site.py", "data/private/p.txt", "other/b.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[".venv"], &[root.join("private").display().to_string()]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    let changed = [
        root.join(".venv").join("lib"),
        root.join("private"),
        root.join("private").join("deeper"),
        dir.path().join("other"),
    ];
    let relisted =
        relist(&old, &changed, &rules, &Progress::default(), MAX_NAME_BYTES).expect("relists");
    assert_eq!(relisted.len(), 0, "{relisted:?}");
}

#[test]
fn a_folder_that_vanished_since_the_scan_is_left_to_its_parent() {
    let dir = tree(&["data/gone/g.txt", "data/a.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::remove_dir_all(root.join("gone")).expect("removed");
    let alone = relist(&old, &[root.join("gone")], &rules, &Progress::default(), MAX_NAME_BYTES);
    assert_eq!(alone.expect("relists").len(), 0);
    let index = updated(&old, &[root.join("gone"), root.clone()], &rules);
    assert_eq!(listing(index, &root), relative(run(slice::from_ref(&root), &rules), &root).0);
}

#[test]
fn a_cancelled_relist_stops() {
    let dir = tree(&["data/a.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    let progress = Progress::default();
    progress.cancel();
    let outcome = relist(&old, &[root], &rules, &progress, MAX_NAME_BYTES);
    assert_eq!(outcome.map(|relisted| relisted.len()), Err(ScanError::Cancelled));
}

#[test]
fn a_drive_root_is_listed_as_the_root_and_not_the_drive_current_folder() {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let drive = builder.push(None, "C:", Meta::dir(0)).expect("fits");
    let data = builder.push(Some(drive), "data", Meta::dir(0)).expect("fits");
    let slashed = builder.push(None, "\\", Meta::dir(0)).expect("fits");
    let index = builder.finish();
    assert_eq!(folder_path(&index, drive), PathBuf::from("C:\\"));
    assert_eq!(folder_path(&index, data), PathBuf::from("C:\\data"));
    assert_eq!(folder_path(&index, slashed), PathBuf::from("\\"));
}

#[test]
fn entries_keep_their_identity_when_their_folder_is_relisted() {
    let dir = tree(&["data/docs/a.txt", "data/docs/sub/s.txt", "data/docs/gone.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::remove_file(root.join("docs").join("gone.txt")).expect("removed");
    write_file(&root.join("docs").join("a.txt"), b"changed");
    let changed = [root.join("docs")];
    let relisted =
        relist(&old, &changed, &rules, &Progress::default(), MAX_NAME_BYTES).expect("relists");
    let (index, renumbering) = merged(&old, relisted, MAX_NAME_BYTES).expect("fits");
    for id in old.ids() {
        let path = old.path(id);
        let now = renumbering.get(id).map(|new| index.path(new));
        let expected = (!path.ends_with("gone.txt")).then_some(path.clone());
        assert_eq!(now, expected, "{path}");
    }
}
