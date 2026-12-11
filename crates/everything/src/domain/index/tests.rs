use proptest::prelude::*;

use super::{BuildError, EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET, fold};
use crate::test_support::{flat_index, index_of};

fn capacities(index: &Index) -> [usize; 8] {
    let names = &index.names;
    [
        index.dirs.capacity(),
        index.modified.capacity(),
        index.parents.capacity(),
        index.sizes.capacity(),
        names.folded.capacity(),
        names.folded_starts.capacity(),
        names.text.capacity(),
        names.text_starts.capacity(),
    ]
}

fn lengths(index: &Index) -> [usize; 8] {
    let names = &index.names;
    [
        index.dirs.len(),
        index.modified.len(),
        index.parents.len(),
        index.sizes.len(),
        names.folded.len(),
        names.folded_starts.len(),
        names.text.len(),
        names.text_starts.len(),
    ]
}

fn files(count: u64) -> Index {
    let names: Vec<String> = (0..count).map(|number| format!("file {number}.txt")).collect();
    flat_index(names.iter().map(|name| (name.as_str(), Meta::file(1, 1))))
}

fn sample() -> Index {
    index_of(&[
        ("C:", Meta::dir(10)),
        ("C:\\Users", Meta::dir(20)),
        ("C:\\Users\\Report.TXT", Meta::file(2048, 30)),
        ("D:", Meta::dir(40)),
    ])
}

const fn id(raw: u32) -> EntryId {
    EntryId(raw)
}

#[test]
fn entries_keep_their_names_metadata_and_paths() {
    let index = sample();
    assert_eq!(index.len(), 4);
    assert_eq!(index.name(id(2)), "Report.TXT");
    assert_eq!(index.names().folded(id(2)), "report.txt");
    assert_eq!(index.meta(id(2)), Meta::file(2048, 30));
    assert_eq!(index.meta(id(1)), Meta::dir(20));
    assert_eq!(index.path(id(2)), "C:\\Users\\Report.TXT");
    assert_eq!(index.folder(id(2)), "C:\\Users");
    assert_eq!(index.folder(id(0)), "");
    assert_eq!(index.parent(id(1)), Some(id(0)));
    assert_eq!(index.parent(id(3)), None);
    assert_eq!(index.path(id(3)), "D:");
}

#[test]
fn ids_cover_every_entry_in_order() {
    assert_eq!(sample().ids().collect::<Vec<_>>(), vec![id(0), id(1), id(2), id(3)]);
    assert_eq!(Index::empty().ids().count(), 0);
}

#[test]
fn unknown_ids_read_as_empty() {
    let index = sample();
    let unknown = id(99);
    assert_eq!(index.name(unknown), "");
    assert_eq!(index.names().folded(unknown), "");
    assert_eq!(index.meta(unknown), Meta::file(0, 0));
    assert_eq!(index.parent(unknown), None);
}

#[test]
fn folded_offsets_map_back_to_their_entry() {
    let index = sample();
    let names = index.names();
    let text = names.folded_text();
    assert_eq!(text, "c:\0users\0report.txt\0d:\0");
    assert_eq!(names.id_at(0, 0), id(0));
    assert_eq!(names.id_at(3, 0), id(1));
    assert_eq!(names.id_at(9, 0), id(2));
    assert_eq!(names.id_at(9, 2), id(2), "from the name holding the offset");
    assert_eq!(names.id_at(text.len().saturating_sub(1), 0), id(3));
    assert_eq!(names.id_at(text.len().saturating_sub(1), 1), id(3));
    assert_eq!(names.folded_start(2), 9);
    assert_eq!(names.folded_start(99), text.len());
}

#[test]
fn a_parent_must_exist_before_its_children() {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    assert_eq!(builder.push(Some(id(0)), "orphan", Meta::dir(0)), Err(BuildError::UnknownParent));
    let root = builder.push(None, "C:", Meta::dir(0)).expect("root fits");
    assert_eq!(builder.push(Some(root), "child", Meta::dir(0)), Ok(id(1)));
    assert_eq!(builder.push(Some(id(1)), "self", Meta::dir(0)), Ok(id(2)));
    assert_eq!(builder.push(Some(id(3)), "itself", Meta::dir(0)), Err(BuildError::UnknownParent));
    assert_eq!(builder.finish().len(), 3);
}

#[test]
fn the_name_limit_is_enforced_without_partial_writes() {
    let mut builder = IndexBuilder::new(8);
    let root = builder.push(None, "abc", Meta::dir(0)).expect("4 folded bytes fit");
    assert_eq!(builder.push(Some(root), "defg", Meta::dir(0)), Err(BuildError::Full));
    assert_eq!(builder.push(Some(root), "def", Meta::dir(0)), Ok(id(1)));
    let index = builder.finish();
    assert_eq!(index.names().folded_text(), "abc\0def\0");
    assert_eq!(index.path(id(1)), "abc\\def");
}

#[test]
fn folding_that_grows_a_name_counts_against_the_limit() {
    let mut builder = IndexBuilder::new(3);
    assert_eq!(builder.push(None, "\u{130}", Meta::dir(0)), Err(BuildError::Full));
    assert_eq!(builder.push(None, "ab", Meta::dir(0)), Ok(id(0)));
    assert_eq!(builder.finish().names().folded_text(), "ab\0");
}

#[test]
fn build_errors_explain_what_to_do() {
    assert!(BuildError::Full.to_string().contains("exclude more paths in Settings"));
    assert!(BuildError::UnknownParent.to_string().contains("before its parent"));
}

#[test]
fn folding_lowercases_per_character_and_neutralises_nul() {
    assert_eq!(fold("\u{c4}bC"), "\u{e4}bc");
    assert_eq!(fold("\u{3a3}\u{391}\u{3a3}"), "\u{3c3}\u{3b1}\u{3c3}");
    assert_eq!(fold("\u{130}"), "i\u{307}");
    assert_eq!(fold("a\0b"), "a\u{fffd}b");
}

#[test]
fn folding_equates_letters_that_share_their_upper_case_letter() {
    assert_eq!(fold("\u{3c2}"), "\u{3c3}", "final sigma");
    assert_eq!(fold("\u{17f}"), "s", "long s");
    assert_eq!(fold("\u{3d0}"), "\u{3b2}", "curled beta");
    assert_eq!(fold("\u{df}"), "\u{df}", "sharp s has no single upper case letter");
    assert_eq!(fold("\u{39f}\u{394}\u{39f}\u{3a3}"), fold("\u{3bf}\u{3b4}\u{3bf}\u{3c2}"));
}

fn chain(names: &[String]) -> (Index, Vec<String>) {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let mut expected: Vec<String> = Vec::new();
    let mut parent: Option<EntryId> = None;
    for (position, name) in names.iter().enumerate() {
        let entry = builder.push(parent, name, Meta::dir(0)).expect("fits");
        expected.push(
            parent.map_or_else(
                || name.clone(),
                |folder| format!("{}\\{name}", expected[folder.slot()]),
            ),
        );
        if !position.is_multiple_of(3) {
            parent = Some(entry);
        }
    }
    (builder.finish(), expected)
}

proptest! {
    #[test]
    fn every_built_path_reads_back(names in prop::collection::vec("[^\\\\\0]{1,8}", 1..40)) {
        let (index, expected) = chain(&names);
        let actual: Vec<String> = index.ids().map(|entry| index.path(entry)).collect();
        prop_assert_eq!(actual, expected);
    }
}

#[test]
fn a_copied_entry_keeps_its_names_and_takes_the_given_meta() {
    let mut original = IndexBuilder::new(NAMES_BUDGET);
    let top = original.push(None, "Top", Meta::dir(0)).expect("fits");
    let child = original.push(Some(top), "Stra\u{df}e.TXT", Meta::file(5, 6)).expect("fits");
    let source = original.finish();
    let mut copy = IndexBuilder::new(NAMES_BUDGET);
    let root = copy.push_copy(None, (&source, top), Meta::dir(1)).expect("fits");
    let copied = copy.push_copy(Some(root), (&source, child), Meta::file(7, 8)).expect("fits");
    let index = copy.finish();
    assert_eq!(index.name(copied), "Stra\u{df}e.TXT");
    assert_eq!(index.names().folded(copied), source.names().folded(child));
    assert_eq!(index.meta(copied), Meta::file(7, 8));
    assert_eq!(index.path(copied), "Top\\Stra\u{df}e.TXT");
    let mut small = IndexBuilder::new(6);
    assert_eq!(small.push_copy(None, (&source, child), Meta::file(0, 0)), Err(BuildError::Full));
    assert_eq!(small.push(None, "ab", Meta::dir(0)), Ok(id(0)));
    assert_eq!(small.finish().names().folded_text(), "ab\0", "nothing of the failed copy is kept");
}

#[test]
fn a_finished_index_holds_no_spare_room() {
    let index = files(37);
    assert_eq!(capacities(&index), lengths(&index));
    assert_eq!(capacities(&Index::empty()), lengths(&Index::empty()));
}

#[test]
fn room_reserved_like_several_indexes_takes_all_of_their_entries() {
    let (first, second) = (files(37), files(21));
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    builder.reserve_like(&[&first, &second]);
    let room = capacities(builder.index());
    for source in [&first, &second] {
        for id in source.ids() {
            let _copied = builder.push_copy(None, (source, id), source.meta(id)).expect("fits");
        }
    }
    assert_eq!(capacities(builder.index()), room, "no buffer had to grow");
    assert_eq!(room, lengths(builder.index()), "and none has room to spare");
}

#[test]
fn a_name_whose_text_outgrows_the_limit_before_its_folded_form_does_is_refused() {
    let mut builder = IndexBuilder::new(5);
    let kelvin = "\u{212a}\u{212a}";
    assert_eq!(builder.push(None, kelvin, Meta::dir(0)), Err(BuildError::Full));
    assert_eq!(builder.index().len(), 0, "nothing of it is kept");
    assert_eq!(builder.push(None, "kk", Meta::dir(0)), Ok(EntryId(0)));
}

#[test]
fn entries_keep_their_creation_time_and_one_never_told_has_none() {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let made = builder.push(None, "D:", Meta::dir(20).with_created(10)).expect("pushed");
    let plain = builder.push(Some(made), "a.txt", Meta::file(5, 30)).expect("pushed");
    let index = builder.finish();
    assert_eq!(index.meta(made).created(), 10);
    assert_eq!(index.meta(made).modified(), 20);
    assert_eq!(index.meta(plain).created(), 0, "unknown");
}
