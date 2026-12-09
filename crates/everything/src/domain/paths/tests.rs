use core::slice;
use core::sync::atomic::{AtomicUsize, Ordering};

use proptest::prelude::*;

use super::PathTerm;
use crate::domain::index::{EntryId, Index, Meta};
use crate::test_support::{index_of, random_tree};

fn naive(index: &Index, needle: &str, id: EntryId) -> bool {
    index.path(id).to_lowercase().contains(needle)
}

fn matcher(index: &Index, term: &PathTerm, reads: &AtomicUsize) -> Vec<bool> {
    let name = |id: EntryId| {
        let _before = reads.fetch_add(1, Ordering::Relaxed);
        index.names().folded(id).as_bytes()
    };
    let folders: Vec<EntryId> = index.ids().filter(|&id| index.meta(id).is_dir()).collect();
    let levels = folders.iter().map(slice::from_ref);
    let states = term.folder_states(levels, index.len(), |id| index.parent(id), name);
    index.ids().map(|id| term.accepts(&states, index.parent(id), name(id))).collect()
}

#[test]
fn terms_match_inside_folder_names_across_separators_and_into_the_entry_name() {
    let index = index_of(&[
        ("C:", Meta::dir(0)),
        ("C:\\docs", Meta::dir(0)),
        ("C:\\docs\\report.pdf", Meta::file(1, 0)),
        ("C:\\docs\\sub", Meta::dir(0)),
        ("C:\\docs\\sub\\deep.txt", Meta::file(1, 0)),
        ("C:\\music", Meta::dir(0)),
        ("C:\\music\\aaab.mp3", Meta::file(1, 0)),
    ]);
    for needle in [
        "docs\\",
        "\\rep",
        "s\\sub\\d",
        "c:\\",
        "\\",
        "aab",
        "aaab.mp3",
        "docs\\sub\\deep.txtx",
        "abab",
    ] {
        let term = PathTerm::new(needle.as_bytes());
        let expected: Vec<bool> = index.ids().map(|id| naive(&index, needle, id)).collect();
        assert_eq!(matcher(&index, &term, &AtomicUsize::new(0)), expected, "{needle}");
    }
}

#[test]
fn every_name_is_read_once_for_the_folders_and_once_for_the_entries() {
    let shape: Vec<(usize, String)> =
        (0..400_usize).map(|number| (number.div_euclid(3), format!("n{number}"))).collect();
    let index = random_tree(&shape);
    let reads = AtomicUsize::new(0);
    let _matches = matcher(&index, &PathTerm::new(b"n1\\n"), &reads);
    let folders = index.ids().filter(|&id| index.meta(id).is_dir()).count();
    let count = reads.load(Ordering::Relaxed);
    assert!(count <= folders + index.len(), "{count} reads");
}

proptest! {
    #[test]
    fn a_path_term_matches_exactly_where_the_full_path_contains_it(
        shape in prop::collection::vec((0..30_usize, "[ab]{1,3}"), 1..40),
        needle in "[ab\\\\]{1,6}",
    ) {
        let index = random_tree(&shape);
        let expected: Vec<bool> = index.ids().map(|id| naive(&index, &needle, id)).collect();
        prop_assert_eq!(matcher(&index, &PathTerm::new(needle.as_bytes()), &AtomicUsize::new(0)), expected);
    }
}
