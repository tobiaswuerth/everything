use alloc::sync::Arc;

use proptest::prelude::*;

use super::{Query, added_levels, quoted, terms, within};
use crate::domain::index::{EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET, fold};
use crate::domain::merge::{Fresh, Kind, Relisted, updated};
use crate::domain::order::{Catalog, Column, Direction};
use crate::domain::rows::sorted;
use crate::domain::snapshot::{Locator, Snapshot};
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
    Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET)
}

fn matched(snapshot: &Snapshot, text: &str) -> Vec<EntryId> {
    let matches = Query::parse(text).matching(snapshot);
    sorted(snapshot, &matches, Column::Name, Direction::Ascending).to_vec()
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
fn a_word_ending_in_final_sigma_matches_its_upper_case_spelling() {
    let index = index_of(&[
        ("C:", Meta::dir(0)),
        ("C:\\\u{39f}\u{394}\u{39f}\u{3a3}.txt", Meta::file(0, 0)),
        ("C:\\\u{3bf}\u{3b4}\u{3bf}\u{3c2}", Meta::dir(0)),
    ]);
    let both = ["C:\\\u{39f}\u{394}\u{39f}\u{3a3}.txt", "C:\\\u{3bf}\u{3b4}\u{3bf}\u{3c2}"];
    assert_eq!(found(&index, "\u{3bf}\u{3b4}\u{3bf}\u{3c2}"), both);
    assert_eq!(found(&index, "\u{39f}\u{394}\u{39f}\u{3a3}"), both);
}

fn grafted_folders(count: u32) -> Snapshot {
    let mut subtree = IndexBuilder::new(NAMES_BUDGET);
    let top = subtree.push(None, "top", Meta::dir(0)).expect("fits");
    for number in 0..count {
        let folder = subtree.push(Some(top), &format!("f{number}"), Meta::dir(0)).expect("fits");
        let _inner = subtree.push(Some(folder), "g", Meta::dir(0)).expect("fits");
        let _file = subtree.push(Some(folder), "x.txt", Meta::file(1, 0)).expect("fits");
    }
    let fresh = Fresh::new("new", Meta::dir(0), Kind::New(Box::new(subtree.finish())));
    let start = snapshot_of(index_of(&[("C:", Meta::dir(0))]));
    let relisted = Relisted::new(EntryId::from_raw(0), Meta::dir(0), vec![fresh]);
    updated(&start, vec![relisted]).expect("applies")
}

#[test]
fn folders_added_since_the_last_merge_are_matched_a_depth_at_a_time() {
    let mut snapshot = grafted_folders(30);
    let path = |id| snapshot.path(id);
    let hits: Vec<String> = matched(&snapshot, "f7\\g").into_iter().map(path).collect();
    assert_eq!(hits, ["C:\\new\\f7\\g"]);
    for gone in ["C:\\new\\f0\\g", "C:\\new\\f0"] {
        let id = Locator::new(&snapshot).locate(gone).expect("added");
        snapshot.delta_mut().remove(id);
    }
    let sizes: Vec<usize> = added_levels(&snapshot).iter().map(Vec::len).collect();
    assert_eq!(sizes, [1, 29, 29], "one pass per depth over the live folders");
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
            prop_assert_eq!(sorted(&snapshot, &matches, column, direction).to_vec(), expected);
        }
    }
}

#[test]
fn a_quoted_term_keeps_its_spaces() {
    assert_eq!(found(&sample(), "\"report 2024\""), ["C:\\Docs\\Report 2024.pdf"]);
    assert_eq!(found(&sample(), "report 2024").len(), 1, "two terms that both match");
    assert_eq!(found(&sample(), "\"t 2\" pdf"), ["C:\\Docs\\Report 2024.pdf"]);
    assert_eq!(found(&sample(), "\"rt 20"), ["C:\\Docs\\Report 2024.pdf"], "open to the end");
    assert_eq!(found(&sample(), "\"\" song").len(), 1, "an empty quote adds nothing");
}

#[test]
fn the_filter_of_an_entry_lists_what_lies_in_its_folder() {
    let index = index_of(&[
        ("C:", Meta::dir(0)),
        ("C:\\My Docs", Meta::dir(0)),
        ("C:\\My Docs\\a.txt", Meta::file(1, 0)),
        ("C:\\My Docs\\Inner", Meta::dir(0)),
        ("C:\\My Docs\\Inner\\b.txt", Meta::file(1, 0)),
        ("C:\\My Docsier", Meta::dir(0)),
        ("C:\\My Docsier\\c.txt", Meta::file(1, 0)),
    ]);
    let snapshot = snapshot_of(index.clone());
    let folder = within(&snapshot, EntryId::from_raw(1));
    assert_eq!(folder, "\"C:\\My Docs\\\"");
    let inside = ["C:\\My Docs\\Inner", "C:\\My Docs\\Inner\\b.txt", "C:\\My Docs\\a.txt"];
    assert_eq!(found(&index, &folder), inside);
    assert_eq!(within(&snapshot, EntryId::from_raw(2)), folder, "a file: the folder it lies in");
    assert_eq!(within(&snapshot, EntryId::from_raw(0)), "C:\\", "no quotes without a space");
}

#[test]
fn a_folder_named_with_a_space_of_another_kind_filters_as_one_term() {
    for space in ['\u{a0}', '\u{3000}'] {
        let folder = format!("C:\\a{space}b");
        let file = format!("{folder}\\f.txt");
        let index = index_of(&[
            ("C:", Meta::dir(0)),
            (&folder, Meta::dir(0)),
            (&file, Meta::file(1, 0)),
            ("C:\\a", Meta::dir(0)),
            ("C:\\a\\b", Meta::dir(0)),
            ("C:\\a\\b\\g.txt", Meta::file(1, 0)),
        ]);
        let filter = within(&snapshot_of(index.clone()), EntryId::from_raw(2));
        assert_eq!(found(&index, &filter), [file], "{space:?}");
    }
}

proptest! {
    #[test]
    fn a_quoted_path_is_one_term_whatever_its_spaces(path in "[a\\\\ \u{a0}\u{3000}\t\u{2028}]{1,12}") {
        prop_assert_eq!(terms(&quoted(path.clone())), [path]);
    }
}
