use alloc::sync::Arc;

use super::{Change, Results};
use crate::app::selection::Pick;
use crate::domain::bits::Bits;
use crate::domain::index::{EntryId, Index, Meta, NAMES_BUDGET};
use crate::domain::merge::{Fresh, Kind, Relisted, compacted, updated};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::index_of;

fn named(snapshot: &Snapshot, rows: &[EntryId], name: &str) -> EntryId {
    rows.iter().copied().find(|&id| snapshot.name(id) == name).expect("listed")
}

fn selected(results: &mut Results) -> Vec<String> {
    let (snapshot, rows, selection) = results.view();
    selection.ordered(rows).into_iter().map(|id| snapshot.name(id).to_owned()).collect()
}

fn click(results: &mut Results, name: &str, pick: Pick) {
    let (snapshot, rows, selection) = results.view();
    let id = named(snapshot, rows, name);
    selection.click(id, pick, rows);
}

fn shown(index: Index) -> Arc<Snapshot> {
    Arc::new(Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET))
}

#[test]
fn live_updates_keep_the_selection_on_its_files_and_a_new_index_clears_it() {
    let old = index_of(&[
        ("R", Meta::dir(0)),
        ("R\\a", Meta::file(1, 0)),
        ("R\\b", Meta::file(2, 0)),
        ("R\\c", Meta::file(3, 0)),
    ]);
    let id = |name: &str| old.ids().find(|&id| old.name(id) == name).expect("indexed");
    let fresh = vec![
        Fresh::new("a", Meta::file(1, 0), Kind::File(Some(id("a")))),
        Fresh::new("c", Meta::file(9, 9), Kind::File(Some(id("c")))),
        Fresh::new("d", Meta::file(4, 0), Kind::File(None)),
    ];
    let relisted = vec![Relisted::new(id("R"), Meta::dir(1), fresh)];
    let first = shown(old.clone());
    let next = Arc::new(updated(&first, relisted).expect("applies"));
    let mut results = Results::new();
    results.replace(first, (Change::Fresh, Bits::default()));
    click(&mut results, "b", Pick::Only);
    click(&mut results, "c", Pick::Toggle);
    results.replace(Arc::clone(&next), (Change::Live, Bits::default()));
    assert_eq!(selected(&mut results), ["c"], "b is gone, c is still c");
    click(&mut results, "a", Pick::Range);
    assert_eq!(selected(&mut results), ["a", "c"], "the anchor stayed on c");
    let (merged, renumbering) = compacted(&next, NAMES_BUDGET).expect("fits");
    results.replace(shown(merged), (Change::Renumbered(&renumbering), Bits::default()));
    assert_eq!(selected(&mut results), ["a", "c"], "merged into a new index, same files");
    assert_eq!(results.generations().0, 3);
    let other = index_of(&[("R", Meta::dir(0)), ("R\\z", Meta::file(1, 0))]);
    results.replace(shown(other), (Change::Fresh, Bits::default()));
    assert_eq!(selected(&mut results), Vec::<String>::new());
    click(&mut results, "z", Pick::Range);
    assert_eq!(selected(&mut results), ["z"], "no anchor survives a new index");
}
