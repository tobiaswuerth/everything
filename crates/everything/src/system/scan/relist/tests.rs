use alloc::sync::Arc;
use core::slice;
use std::fs;
use std::path::{Path, PathBuf};

use super::super::tests::{relative, rules, run};
use super::super::{Progress, ScanError, ScanReport};
use super::{folder_path, relist};
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::index::{Index, IndexBuilder, MAX_NAME_BYTES, Meta};
use crate::domain::merge::{compacted, updated};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{Locked, hidden, tree, write_file};

fn listing(index: Index, root: &Path) -> Vec<(String, Meta)> {
    relative(ScanReport::new(index, Vec::new()), root).0
}

fn snapshot_of(index: Index) -> Snapshot {
    Snapshot::new(Arc::new(Catalog::new(index)), MAX_NAME_BYTES)
}

fn listings(folders: &[PathBuf]) -> Changes {
    folders.iter().cloned().map(Changes::listing).collect()
}

fn reported(snapshot: &Snapshot, changes: &Changes, rules: &ExcludeRules) -> Snapshot {
    let relisted =
        relist(snapshot, changes, rules, &Progress::default(), MAX_NAME_BYTES).expect("relists");
    updated(snapshot, relisted.into_parts().0).expect("applies")
}

fn live(snapshot: &Snapshot, changed: &[PathBuf], rules: &ExcludeRules) -> Snapshot {
    reported(snapshot, &listings(changed), rules)
}

fn merged(snapshot: &Snapshot) -> Index {
    compacted(snapshot, MAX_NAME_BYTES).expect("fits").0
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
    let index = merged(&live(&snapshot_of(old), &changed, &rules));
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
    let snapshot = snapshot_of(old);
    let relisted =
        relist(&snapshot, &listings(&changed), &rules, &Progress::default(), MAX_NAME_BYTES);
    let (folders, unreadable) = relisted.expect("relists").into_parts();
    assert_eq!((folders.len(), unreadable.len()), (0, 0));
}

#[test]
fn a_folder_that_vanished_since_the_scan_is_left_to_its_parent() {
    let dir = tree(&["data/gone/g.txt", "data/a.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::remove_dir_all(root.join("gone")).expect("removed");
    let snapshot = snapshot_of(old);
    let alone = relist(
        &snapshot,
        &listings(&[root.join("gone")]),
        &rules,
        &Progress::default(),
        MAX_NAME_BYTES,
    );
    assert_eq!(alone.expect("relists").into_parts().0.len(), 0);
    let index = merged(&live(&snapshot, &[root.join("gone"), root.clone()], &rules));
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
    let outcome = relist(&snapshot_of(old), &listings(&[root]), &rules, &progress, MAX_NAME_BYTES);
    assert_eq!(outcome.map(|relisted| relisted.into_parts().0.len()), Err(ScanError::Cancelled));
}

#[test]
fn a_drive_root_is_listed_as_the_root_and_not_the_drive_current_folder() {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let drive = builder.push(None, "C:", Meta::dir(0)).expect("fits");
    let data = builder.push(Some(drive), "data", Meta::dir(0)).expect("fits");
    let slashed = builder.push(None, "\\", Meta::dir(0)).expect("fits");
    let snapshot = snapshot_of(builder.finish());
    assert_eq!(folder_path(&snapshot, drive), PathBuf::from("C:\\"));
    assert_eq!(folder_path(&snapshot, data), PathBuf::from("C:\\data"));
    assert_eq!(folder_path(&snapshot, slashed), PathBuf::from("\\"));
}

#[test]
fn entries_keep_their_identity_when_their_folder_is_relisted() {
    let dir = tree(&["data/docs/a.txt", "data/docs/sub/s.txt", "data/docs/gone.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::remove_file(root.join("docs").join("gone.txt")).expect("removed");
    write_file(&root.join("docs").join("a.txt"), b"changed");
    let next = live(&snapshot_of(old.clone()), &[root.join("docs")], &rules);
    for id in old.ids() {
        let path = old.path(id);
        let now = next.alive(id).then(|| next.path(id));
        let expected = (!path.ends_with("gone.txt")).then_some(path.clone());
        assert_eq!(now, expected, "{path}");
    }
}

#[test]
fn changes_on_top_of_earlier_live_updates_still_give_what_a_new_scan_gives() {
    let dir = tree(&["data/docs/a.txt", "data/old/o.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    write_file(&root.join("new").join("deep").join("n.txt"), b"n");
    let first = live(&snapshot_of(old), slice::from_ref(&root), &rules);
    write_file(&root.join("new").join("deep").join("m.txt"), b"m");
    write_file(&root.join("new").join("deep").join("n.txt"), b"longer");
    fs::remove_dir_all(root.join("old")).expect("removed");
    write_file(&root.join("old").join("again.txt"), b"a");
    let changed = [root.join("new").join("deep"), root.clone(), root.join("old")];
    let second = live(&first, &changed, &rules);
    fs::remove_dir_all(root.join("new")).expect("removed");
    let third = live(&second, slice::from_ref(&root), &rules);
    assert_eq!(listing(merged(&second), &root).len(), 9);
    assert_eq!(
        listing(merged(&third), &root),
        relative(run(slice::from_ref(&root), &rules), &root).0
    );
}

#[test]
fn folders_renamed_away_and_made_again_or_replaced_hold_what_is_on_disk_now() {
    let dir = tree(&[
        "data/docs/a.txt",
        "data/docs/sub/s.txt",
        "data/gone/g.txt",
        "data/other/sub/o.txt",
    ]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::rename(root.join("docs"), root.join("old")).expect("renamed away");
    write_file(&root.join("docs").join("sub").join("fresh.txt"), b"f");
    fs::remove_dir_all(root.join("gone")).expect("removed");
    fs::rename(root.join("other"), root.join("gone")).expect("moved into its place");
    let changes = [
        Changes::arrival(root.join("old")),
        Changes::arrival(root.join("docs")),
        Changes::arrival(root.join("docs").join("sub")),
        Changes::listing(root.join("docs").join("sub")),
        Changes::arrival(root.join("gone")),
    ];
    let index = merged(&reported(&snapshot_of(old), &changes.into_iter().collect(), &rules));
    assert_eq!(listing(index, &root), relative(run(slice::from_ref(&root), &rules), &root).0);
}

#[test]
fn folders_that_cannot_be_read_are_reported_and_listed_empty_as_in_a_scan() {
    let dir = tree(&["data/docs/a.txt", "data/old/o.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    let snapshot = snapshot_of(old);
    write_file(&root.join("new").join("locked").join("secret.txt"), b"s");
    let locks = [Locked::new(&root.join("new").join("locked")), Locked::new(&root.join("old"))];
    let changes = listings(&[root.clone(), root.join("old")]);
    let relisted = relist(&snapshot, &changes, &rules, &Progress::default(), MAX_NAME_BYTES);
    let scanned = relative(run(slice::from_ref(&root), &rules), &root);
    drop(locks);
    let (folders, unreadable) = relisted.expect("relists").into_parts();
    let index = merged(&updated(&snapshot, folders).expect("applies"));
    assert_eq!(listing(index, &root), scanned.0);
    let mut reported: Vec<String> = unreadable;
    reported.sort();
    assert_eq!(reported, scanned.1);
}

#[test]
fn a_new_folder_inside_a_known_one_leaves_the_known_one_as_it_was() {
    let dir = tree(&["data/docs/a.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    let snapshot = snapshot_of(old);
    write_file(&root.join("docs").join("new").join("n.txt"), b"n");
    let changes = [Changes::arrival(root.join("docs").join("new")), Changes::listing(root.clone())];
    let relisted = relist(
        &snapshot,
        &changes.into_iter().collect(),
        &rules,
        &Progress::default(),
        MAX_NAME_BYTES,
    );
    let kinds = format!("{:?}", relisted.expect("relists").into_parts().0);
    assert!(kinds.contains("Kept"), "docs is kept, not scanned again: {kinds}");
}

#[test]
fn junctions_keep_their_identity_and_a_folder_replaced_by_one_loses_its_contents() {
    let dir = tree(&["data/real/inner.txt", "data/swap/old.txt"]);
    let root = dir.path().join("data");
    junction(&root.join("link"), &root.join("real"));
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    let link = old.ids().find(|&id| old.name(id) == "link").expect("indexed");
    fs::remove_dir_all(root.join("swap")).expect("removed");
    junction(&root.join("swap"), &root.join("real"));
    let next = live(&snapshot_of(old), slice::from_ref(&root), &rules);
    assert!(next.alive(link), "the junction is the same entry");
    assert_eq!(
        listing(merged(&next), &root),
        relative(run(slice::from_ref(&root), &rules), &root).0
    );
}

#[test]
fn exclusions_that_match_above_a_root_do_not_hide_changes_below_it() {
    let dir = tree(&["node_modules/pkg/a.txt"]);
    let root = dir.path().join("node_modules").join("pkg");
    let rules = rules(&["node_modules"], &[dir.path().display().to_string()]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    write_file(&root.join("b.txt"), b"b");
    let index = merged(&live(&snapshot_of(old), slice::from_ref(&root), &rules));
    assert_eq!(listing(index, &root), relative(run(slice::from_ref(&root), &rules), &root).0);
}
