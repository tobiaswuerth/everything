use alloc::sync::Arc;

use proptest::prelude::*;

use super::Query;
use crate::domain::index::{EntryId, Index, MAX_NAME_BYTES, Meta, fold};
use crate::domain::order::{Catalog, Column, Direction};
use crate::domain::rows::sorted;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{flat_index, index_of, random_tree, sorted_paths};

fn sample() -> Index {
    index_of(&[
        ("C:", Meta::dir(0)),
        ("C:\\Docs", Meta::dir(0)),
        ("C:\\Docs\\Report 2024.pdf", Meta::file(5, 0)),
        ("C:\\Docs\\report-draft.docx", Meta::file(9, 0)),
        ("C:\\Music", Meta::dir(0)),
        ("C:\\Music\\Reports", Meta::dir(0)),
        ("C:\\Music\\Reports\\song.mp3", Meta::file(1, 0)),
    ])
}

fn snapshot_of(index: Index) -> Snapshot {
    Snapshot::new(Arc::new(Catalog::new(index)), MAX_NAME_BYTES)
}

fn matched(snapshot: &Snapshot, text: &str) -> Vec<EntryId> {
    let matches = Query::parse(text).matching(snapshot);
    sorted(snapshot, &matches, Column::Name, Direction::Ascending)
}

fn found(index: &Index, text: &str) -> Vec<String> {
    sorted_paths(index, &matched(&snapshot_of(index.clone()), text))
}

#[test]
fn an_empty_query_matches_everything() {
    let index = sample();
    assert_eq!(found(&index, "").len(), index.len());
    assert_eq!(found(&index, "   ").len(), index.len());
}

#[test]
fn a_term_matches_names_containing_it_in_any_case() {
    assert_eq!(
        found(&sample(), "REPORT"),
        ["C:\\Docs\\Report 2024.pdf", "C:\\Docs\\report-draft.docx", "C:\\Music\\Reports"]
    );
}

#[test]
fn every_term_must_match() {
    assert_eq!(found(&sample(), "report 2024"), ["C:\\Docs\\Report 2024.pdf"]);
    assert_eq!(found(&sample(), "2024 report"), ["C:\\Docs\\Report 2024.pdf"]);
    assert_eq!(found(&sample(), "report nothing"), Vec::<String>::new());
}

#[test]
fn a_term_with_a_separator_matches_the_full_path() {
    assert_eq!(found(&sample(), "docs\\rep"), found(&sample(), "DOCS/rep"));
    assert_eq!(
        found(&sample(), "docs/rep"),
        ["C:\\Docs\\Report 2024.pdf", "C:\\Docs\\report-draft.docx"]
    );
    assert_eq!(found(&sample(), "music\\ mp3"), ["C:\\Music\\Reports\\song.mp3"]);
    assert_eq!(found(&sample(), "music\\ docs\\"), Vec::<String>::new());
}

#[test]
fn terms_never_match_across_two_names() {
    assert_eq!(found(&sample(), "c:docs"), Vec::<String>::new());
    assert_eq!(found(&sample(), "\0"), Vec::<String>::new());
}

#[test]
fn many_hits_in_one_name_count_once() {
    let index = index_of(&[("C:", Meta::dir(0)), ("C:\\aaaa", Meta::file(0, 0))]);
    assert_eq!(matched(&snapshot_of(index), "a").len(), 1);
}

#[test]
fn results_follow_the_chosen_column_and_direction() {
    let snapshot = snapshot_of(sample());
    let matches = Query::parse("report").matching(&snapshot);
    let names = |column, direction| -> Vec<String> {
        sorted(&snapshot, &matches, column, direction)
            .iter()
            .map(|&id| snapshot.name(id).to_owned())
            .collect()
    };
    assert_eq!(
        names(Column::Size, Direction::Ascending),
        ["Reports", "Report 2024.pdf", "report-draft.docx"]
    );
    assert_eq!(
        names(Column::Size, Direction::Descending),
        ["report-draft.docx", "Report 2024.pdf", "Reports"]
    );
}

proptest! {
    #[test]
    fn matching_agrees_with_a_naive_scan(
        names in prop::collection::vec("[abcAB\u{e4}\u{c4} ]{0,6}", 0..60),
        text in "[abcAB\u{e4} ]{0,5}",
    ) {
        let index = flat_index(names.iter().map(|name| (name.as_str(), Meta::file(0, 0))));
        let terms: Vec<String> = text.split_whitespace().map(fold).collect();
        let expected: Vec<EntryId> = index
            .ids()
            .filter(|&id| terms.iter().all(|term| fold(index.name(id)).contains(term.as_str())))
            .collect();
        let mut actual = matched(&snapshot_of(index), &text);
        actual.sort_unstable();
        prop_assert_eq!(actual, expected);
    }
}

fn naive_match(index: &Index, terms: &[String], id: EntryId) -> bool {
    terms.iter().all(|term| {
        let haystack = if term.contains('\\') { index.path(id) } else { index.name(id).to_owned() };
        fold(&haystack).contains(term.as_str())
    })
}

proptest! {
    #[test]
    fn every_sorted_result_list_is_the_sort_order_filtered_by_the_query(
        shape in prop::collection::vec((0..30_usize, "[abAB]{1,3}"), 1..40),
        text in "[ab/ ]{0,7}",
        descending in any::<bool>(),
    ) {
        let snapshot = snapshot_of(random_tree(&shape));
        let (catalog, index) = (snapshot.main(), snapshot.main().index());
        let matches = Query::parse(&text).matching(&snapshot);
        let terms: Vec<String> =
            text.split_whitespace().map(|term| fold(term).replace('/', "\\")).collect();
        let direction = if descending { Direction::Descending } else { Direction::Ascending };
        for column in Column::ALL {
            let mut expected: Vec<EntryId> = catalog
                .order(column)
                .iter()
                .copied()
                .filter(|&id| naive_match(index, &terms, id))
                .collect();
            if descending {
                expected.reverse();
            }
            prop_assert_eq!(sorted(&snapshot, &matches, column, direction), expected);
        }
    }
}
