use alloc::sync::Arc;

use super::{Pick, Selection};
use crate::domain::index::{EntryId, Index, Meta, NAMES_BUDGET};
use crate::domain::merge::{Fresh, Kind, Relisted, compacted, updated};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{flat_index, index_of};

fn rows(count: usize) -> (Index, Vec<EntryId>) {
    let names: Vec<String> = (0..count).map(|number| format!("file-{number}")).collect();
    let index = flat_index(names.iter().map(|name| (name.as_str(), Meta::file(0, 0))));
    let ids = index.ids().skip(1).collect();
    (index, ids)
}

#[test]
fn a_plain_click_selects_only_that_row() {
    let (_index, ids) = rows(5);
    let mut selection = Selection::default();
    selection.click(ids[1], Pick::Only, &ids);
    selection.click(ids[3], Pick::Only, &ids);
    assert_eq!(selection.ordered(&ids), [ids[3]]);
    assert!(selection.contains(ids[3]) && !selection.contains(ids[1]));
}

#[test]
fn control_click_toggles_rows_in_and_out() {
    let (_index, ids) = rows(5);
    let mut selection = Selection::default();
    selection.click(ids[3], Pick::Only, &ids);
    selection.click(ids[0], Pick::Toggle, &ids);
    assert_eq!(selection.ordered(&ids), [ids[0], ids[3]], "listed in display order");
    selection.click(ids[3], Pick::Toggle, &ids);
    assert_eq!(selection.ordered(&ids), [ids[0]]);
}

#[test]
fn shift_click_selects_the_range_from_the_last_click_in_either_direction() {
    let (_index, ids) = rows(6);
    let mut selection = Selection::default();
    selection.click(ids[1], Pick::Only, &ids);
    selection.click(ids[3], Pick::Range, &ids);
    assert_eq!(selection.ordered(&ids), [ids[1], ids[2], ids[3]]);
    selection.click(ids[0], Pick::Range, &ids);
    assert_eq!(selection.ordered(&ids), [ids[0], ids[1]], "the anchor stays at the plain click");
    let mut fresh = Selection::default();
    fresh.click(ids[4], Pick::Range, &ids);
    assert_eq!(fresh.ordered(&ids), [ids[4]], "without an anchor a range is one row");
}

#[test]
fn a_right_click_outside_the_selection_selects_only_that_row() {
    let (_index, ids) = rows(4);
    let mut selection = Selection::default();
    selection.click(ids[0], Pick::Only, &ids);
    selection.click(ids[1], Pick::Toggle, &ids);
    selection.ensure(ids[1], &ids);
    assert_eq!(selection.ordered(&ids), [ids[0], ids[1]], "inside: kept");
    selection.ensure(ids[3], &ids);
    assert_eq!(selection.ordered(&ids), [ids[3]], "outside: replaced");
}

#[test]
fn every_click_picks_its_row_and_the_pick_follows_the_entry_into_a_new_index() {
    let old = index_of(&[
        ("R", Meta::dir(0)),
        ("R\\a", Meta::file(1, 0)),
        ("R\\b", Meta::file(2, 0)),
        ("R\\c", Meta::file(3, 0)),
    ]);
    let id = |name: &str| old.ids().find(|&id| old.name(id) == name).expect("indexed");
    let ids: Vec<EntryId> = old.ids().collect();
    let mut selection = Selection::default();
    assert_eq!(selection.picked(), None);
    selection.click(id("a"), Pick::Only, &ids);
    selection.click(id("c"), Pick::Range, &ids);
    assert_eq!(selection.picked(), Some(id("c")), "the clicked row, not the anchor");
    let fresh = vec![Fresh::new("c", Meta::file(3, 0), Kind::File(Some(id("c"))))];
    let relisted = vec![Relisted::new(id("R"), Meta::dir(1), fresh)];
    let first = Snapshot::new(Arc::new(Catalog::new(old.clone())), NAMES_BUDGET);
    let next = updated(&first, relisted).expect("a and b are gone");
    let (merged, renumbering) = compacted(&next, NAMES_BUDGET).expect("fits");
    selection.renumber(&renumbering);
    let picked = selection.picked().expect("still there");
    assert_ne!(picked, id("c"), "c moved");
    assert_eq!(merged.name(picked), "c");
}

#[test]
fn a_range_whose_anchor_is_filtered_out_selects_only_the_clicked_row() {
    let (_index, ids) = rows(5);
    let mut selection = Selection::default();
    selection.click(ids[1], Pick::Only, &ids);
    let filtered: Vec<EntryId> = ids.iter().copied().filter(|&id| id != ids[1]).collect();
    selection.click(ids[3], Pick::Range, &filtered);
    assert_eq!(selection.ordered(&ids), [ids[3]]);
}
