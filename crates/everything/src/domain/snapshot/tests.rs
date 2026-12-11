use alloc::sync::Arc;

use super::{Locator, Snapshot, children, folder, folders_named, named};
use crate::domain::index::{EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET};
use crate::domain::merge::{Fresh, Kind, Relisted, updated};
use crate::domain::order::Catalog;
use crate::test_support::index_of;

fn id(index: &Index, path: &str) -> EntryId {
    index.ids().find(|&id| index.path(id) == path).expect("indexed")
}

fn sample() -> Index {
    index_of(&[
        ("R", Meta::dir(1)),
        ("R\\docs", Meta::dir(2)),
        ("R\\docs\\a.txt", Meta::file(10, 3)),
        ("R\\docs\\old", Meta::dir(4)),
        ("R\\docs\\Old", Meta::dir(4)),
        ("R\\music", Meta::dir(6)),
        ("R\\music.txt", Meta::file(7, 7)),
    ])
}

fn locate(snapshot: &Snapshot, path: &str) -> Option<EntryId> {
    Locator::new(snapshot).locate(path)
}

fn snapshot_of(index: Index) -> Snapshot {
    Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET)
}

#[test]
fn locating_finds_the_deepest_indexed_folder_on_a_path() {
    let index = sample();
    let snapshot = snapshot_of(index.clone());
    assert_eq!(locate(&snapshot, "R\\docs"), Some(id(&index, "R\\docs")));
    assert_eq!(locate(&snapshot, "R\\docs\\Old"), Some(id(&index, "R\\docs\\Old")), "exact case");
    assert_eq!(locate(&snapshot, "R\\docs\\old\\"), Some(id(&index, "R\\docs\\old")));
    assert_eq!(locate(&snapshot, "R\\docs\\new\\deeper"), Some(id(&index, "R\\docs")));
    assert_eq!(
        locate(&snapshot, "R\\docs\\a.txt"),
        Some(id(&index, "R\\docs")),
        "a file is no folder"
    );
    assert_eq!(locate(&snapshot, "R/music"), Some(id(&index, "R\\music")));
    assert_eq!(locate(&snapshot, "R"), Some(id(&index, "R")));
    assert_eq!(locate(&snapshot, "Q\\docs"), None, "outside every root");
    assert_eq!(locate(&snapshot, "Rx\\docs"), None, "roots match whole");
}

#[test]
fn roots_with_several_parts_overlapping_names_or_a_final_separator_are_told_apart() {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let short = builder.push(None, "D:\\data", Meta::dir(0)).expect("fits");
    let long = builder.push(None, "D:\\data2", Meta::dir(0)).expect("fits");
    let inner = builder.push(Some(long), "x", Meta::dir(0)).expect("fits");
    let top = builder.push(None, "\\", Meta::dir(0)).expect("fits");
    let snapshot = snapshot_of(builder.finish());
    assert_eq!(locate(&snapshot, "D:\\data2\\x\\y"), Some(inner));
    assert_eq!(locate(&snapshot, "D:\\data\\x"), Some(short));
    assert_eq!(locate(&snapshot, "\\elsewhere"), Some(top));
}

#[test]
fn added_removed_and_changed_entries_read_like_indexed_ones() {
    let index = sample();
    let (docs, music) = (id(&index, "R\\docs"), id(&index, "R\\music"));
    let kept = Fresh::new("old", Meta::dir(40), Kind::Kept(id(&index, "R\\docs\\old")));
    let subtree = index_of(&[("top", Meta::dir(0)), ("top\\deep.txt", Meta::file(3, 4))]);
    let fresh = vec![kept, Fresh::new("new", Meta::dir(41), Kind::New(Box::new(subtree)))];
    let relisted = vec![Relisted::new(docs, Meta::dir(42), fresh)];
    let snapshot = updated(&snapshot_of(index.clone()), relisted).expect("applies");
    let new = locate(&snapshot, "R\\docs\\new").expect("added");
    let deep = locate(&snapshot, "R\\docs\\new\\deep.txt").expect("parent folder");
    assert_eq!(deep, new, "files are no folders");
    let file = named(&snapshot, new)["deep.txt"];
    assert_eq!(snapshot.path(file), "R\\docs\\new\\deep.txt");
    assert_eq!(folder(&snapshot, file), "R\\docs\\new");
    assert_eq!(folder(&snapshot, music), "R");
    assert_eq!((snapshot.meta(file), snapshot.meta(docs)), (Meta::file(3, 4), Meta::dir(42)));
    assert_eq!(snapshot.folded(new), "new");
    assert!(
        !snapshot.alive(id(&index, "R\\docs\\a.txt"))
            && !snapshot.alive(id(&index, "R\\docs\\Old"))
    );
    assert!(!snapshot.alive(EntryId::from_raw(9_999)), "unknown ids are not alive");
    let mut names: Vec<&str> =
        children(&snapshot, docs).into_iter().map(|child| snapshot.name(child)).collect();
    names.sort_unstable();
    assert_eq!(names, ["new", "old"]);
}

#[test]
fn locating_many_paths_in_one_batch_lists_each_folder_once() {
    let names: Vec<String> = (0..500_u32).map(|number| format!("R\\big\\f{number}")).collect();
    let mut rows: Vec<(&str, Meta)> = vec![("R", Meta::dir(0)), ("R\\big", Meta::dir(0))];
    rows.extend(names.iter().map(|name| (name.as_str(), Meta::dir(0))));
    let index = index_of(&rows);
    let snapshot = snapshot_of(index.clone());
    let mut listed = 0_usize;
    let mut locator = Locator::listing(&snapshot, |listing, folder| {
        listed = listed.saturating_add(1);
        folders_named(listing, folder)
    });
    for name in &names {
        assert_eq!(locator.locate(name), Some(id(&index, name)));
    }
    drop(locator);
    assert_eq!(listed, 2, "the root and the big folder, each once");
}
