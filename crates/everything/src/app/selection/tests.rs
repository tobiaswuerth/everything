use super::{Pick, Selection};
use crate::domain::index::{EntryId, Index, Meta};
use crate::test_support::flat_index;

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
fn a_new_index_generation_clears_the_selection() {
    let (_index, ids) = rows(3);
    let mut selection = Selection::default();
    selection.sync(1);
    selection.click(ids[2], Pick::Only, &ids);
    selection.sync(1);
    assert_eq!(selection.ordered(&ids), [ids[2]]);
    selection.sync(2);
    assert_eq!(selection.ordered(&ids), Vec::<EntryId>::new());
    selection.click(ids[0], Pick::Range, &ids);
    assert_eq!(selection.ordered(&ids), [ids[0]], "the old anchor is gone too");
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
