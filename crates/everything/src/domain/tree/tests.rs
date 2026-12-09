use super::Tree;
use crate::domain::index::{EntryId, Index, Meta};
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
        ("Q", Meta::dir(0)),
    ])
}

#[test]
fn children_and_roots_follow_the_order_given() {
    let index = sample();
    let mut alphabetical: Vec<EntryId> = index.ids().collect();
    alphabetical.sort_by_key(|&id| index.name(id));
    let tree = Tree::ordered(&index, alphabetical);
    let docs = id(&index, "R\\docs");
    let names: Vec<&str> = tree.children(docs).iter().map(|&child| index.name(child)).collect();
    assert_eq!(names, ["Old", "a.txt", "old"]);
    assert_eq!(tree.roots(), [id(&index, "Q"), id(&index, "R")]);
    assert_eq!(tree.children(id(&index, "R\\music")), []);
    assert_eq!(Tree::new(&index).roots(), [id(&index, "R"), id(&index, "Q")], "id order");
    assert_eq!(Tree::default().children(docs), [], "no entries, no children");
}
