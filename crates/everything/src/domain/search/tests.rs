use proptest::prelude::*;

use super::{Query, sorted};
use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta, fold};
use crate::domain::order::{Catalog, Column, Direction};
use crate::test_support::{index_of, sorted_paths};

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

fn found(index: &Index, text: &str) -> Vec<String> {
    sorted_paths(index, &Query::parse(text).matching(index))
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
    assert_eq!(Query::parse("a").matching(&index).len(), 1);
}

#[test]
fn results_follow_the_chosen_column_and_direction() {
    let catalog = Catalog::new(sample());
    let matches = Query::parse("report").matching(catalog.index());
    let names = |column, direction| -> Vec<String> {
        sorted(&catalog, &matches, column, direction)
            .iter()
            .map(|&id| catalog.index().name(id).to_owned())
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

fn flat_index(names: &[String]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let root = builder.push(None, "R:", Meta::dir(0)).expect("root fits");
    for name in names {
        let _id = builder.push(Some(root), name, Meta::file(0, 0)).expect("fits");
    }
    builder.finish()
}

proptest! {
    #[test]
    fn matching_agrees_with_a_naive_scan(
        names in prop::collection::vec("[abcAB\u{e4}\u{c4} ]{0,6}", 0..60),
        text in "[abcAB\u{e4} ]{0,5}",
    ) {
        let index = flat_index(&names);
        let terms: Vec<String> = text.split_whitespace().map(fold).collect();
        let expected: Vec<EntryId> = index
            .ids()
            .filter(|&id| terms.iter().all(|term| fold(index.name(id)).contains(term.as_str())))
            .collect();
        let mut actual = Query::parse(&text).matching(&index);
        actual.sort_unstable();
        prop_assert_eq!(actual, expected);
    }
}
