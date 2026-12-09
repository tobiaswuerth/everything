use std::collections::HashMap;

use super::Tree;
use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta};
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

#[test]
fn locating_finds_the_deepest_indexed_folder_on_a_path() {
    let index = sample();
    let tree = Tree::new(&index);
    assert_eq!(tree.locate("R\\docs"), Some(id(&index, "R\\docs")));
    assert_eq!(tree.locate("R\\docs\\Old"), Some(id(&index, "R\\docs\\Old")), "exact case");
    assert_eq!(tree.locate("R\\docs\\old\\"), Some(id(&index, "R\\docs\\old")));
    assert_eq!(tree.locate("R\\docs\\new\\deeper"), Some(id(&index, "R\\docs")));
    assert_eq!(tree.locate("R\\docs\\a.txt"), Some(id(&index, "R\\docs")), "a file is no folder");
    assert_eq!(tree.locate("R/music"), Some(id(&index, "R\\music")));
    assert_eq!(tree.locate("R"), Some(id(&index, "R")));
    assert_eq!(tree.locate("Q\\docs"), None, "outside every root");
    assert_eq!(tree.locate("Rx\\docs"), None, "roots match whole");
}

#[test]
fn roots_with_several_parts_overlapping_names_or_a_final_separator_are_told_apart() {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let short = builder.push(None, "D:\\data", Meta::dir(0)).expect("fits");
    let long = builder.push(None, "D:\\data2", Meta::dir(0)).expect("fits");
    let inner = builder.push(Some(long), "x", Meta::dir(0)).expect("fits");
    let top = builder.push(None, "\\", Meta::dir(0)).expect("fits");
    let index = builder.finish();
    let tree = Tree::new(&index);
    assert_eq!(tree.locate("D:\\data2\\x\\y"), Some(inner));
    assert_eq!(tree.locate("D:\\data\\x"), Some(short));
    assert_eq!(tree.locate("\\elsewhere"), Some(top));
}

#[test]
fn children_and_roots_come_in_key_order_and_names_map_to_children() {
    let index = sample();
    let mut alphabetical: Vec<EntryId> = index.ids().collect();
    alphabetical.sort_by_key(|&id| index.name(id));
    let tree = Tree::ordered(&index, alphabetical);
    let docs = id(&index, "R\\docs");
    let names: Vec<&str> = tree.children(docs).iter().map(|&child| index.name(child)).collect();
    assert_eq!(names, ["Old", "a.txt", "old"]);
    assert_eq!(tree.roots(), [id(&index, "R")]);
    assert_eq!(tree.children(id(&index, "R\\music")), []);
    let by_name = Tree::new(&index).named(docs);
    let expected: HashMap<&str, EntryId> =
        ["a.txt", "old", "Old"].map(|name| (name, id(&index, &format!("R\\docs\\{name}")))).into();
    assert_eq!(by_name, expected);
}
