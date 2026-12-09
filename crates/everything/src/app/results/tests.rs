use alloc::sync::Arc;

use super::Results;
use crate::app::selection::Pick;
use crate::domain::index::{EntryId, Index, Meta};
use crate::domain::merge::{Fresh, Kind, Relisted, merged};
use crate::domain::order::Catalog;
use crate::test_support::index_of;

fn named(index: &Index, name: &str) -> EntryId {
    index.ids().find(|&id| index.name(id) == name).expect("indexed")
}

fn selected(results: &mut Results) -> Vec<String> {
    let (index, rows, selection) = results.view();
    selection.ordered(rows).into_iter().map(|id| index.name(id).to_owned()).collect()
}

fn click(results: &mut Results, name: &str, pick: Pick) {
    let (index, rows, selection) = results.view();
    let id = named(index, name);
    selection.click(id, pick, rows);
}

#[test]
fn a_live_update_keeps_the_selection_on_the_same_files_and_a_new_index_clears_it() {
    let old = index_of(&[
        ("R", Meta::dir(0)),
        ("R\\a", Meta::file(1, 0)),
        ("R\\b", Meta::file(2, 0)),
        ("R\\c", Meta::file(3, 0)),
    ]);
    let fresh = vec![
        Fresh::new("a", Meta::file(1, 0), Kind::File(Some(named(&old, "a")))),
        Fresh::new("c", Meta::file(9, 9), Kind::File(Some(named(&old, "c")))),
        Fresh::new("d", Meta::file(4, 0), Kind::File(None)),
    ];
    let relisted = vec![Relisted::new(named(&old, "R"), Meta::dir(1), fresh)];
    let (new, renumbering) = merged(&old, relisted, u32::MAX).expect("fits");
    let mut results = Results::new();
    results.replace_catalog(Arc::new(Catalog::new(old)), None);
    click(&mut results, "b", Pick::Only);
    click(&mut results, "c", Pick::Toggle);
    results.replace_catalog(Arc::new(Catalog::new(new)), Some(&renumbering));
    assert_eq!(selected(&mut results), ["c"], "b is gone, c is still c");
    click(&mut results, "a", Pick::Range);
    assert_eq!(selected(&mut results), ["a", "c"], "the anchor followed c");
    assert_eq!(results.generation(), 2);
    let other =
        index_of(&[("R", Meta::dir(0)), ("R\\a", Meta::file(1, 0)), ("R\\z", Meta::file(1, 0))]);
    results.replace_catalog(Arc::new(Catalog::new(other)), None);
    assert_eq!(selected(&mut results), Vec::<String>::new());
    click(&mut results, "z", Pick::Range);
    assert_eq!(selected(&mut results), ["z"], "no anchor survives a new index");
}
