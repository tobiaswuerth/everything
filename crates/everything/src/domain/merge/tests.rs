use alloc::collections::BTreeSet;
use alloc::sync::Arc;

use proptest::prelude::*;

use super::{
    Fresh, Kind, MergeError, Relisted, Renumbering, compacted, live, needs_compaction, purged,
    settled, updated,
};
use crate::domain::index::{BuildError, EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET};
use crate::domain::order::Catalog;
use crate::domain::snapshot::Snapshot;
use crate::test_support::{
    Step, build, changed, flat_index, index_of, initial, listing, relists, root,
};

// Names that differ only in case or in the form of a letter fold alike, so their order rests on
// the exact name.
const NAMES: &str = "[aAbB\u{e4}\u{c4}\u{3c2}\u{3c3}]{1,2}";

fn merged(
    old: &Index,
    relisted: Vec<Relisted>,
    limit: u32,
) -> Result<(Index, Renumbering), MergeError> {
    let snapshot = Snapshot::new(Arc::new(Catalog::new(old.clone())), limit);
    compacted(&updated(&snapshot, relisted)?, limit)
}

fn id(index: &Index, path: &str) -> EntryId {
    index.ids().find(|&id| index.path(id) == path).expect("indexed")
}

fn sample() -> Index {
    index_of(&[
        ("R", Meta::dir(1)),
        ("R\\docs", Meta::dir(2)),
        ("R\\docs\\a.txt", Meta::file(10, 3)),
        ("R\\docs\\old", Meta::dir(4)),
        ("R\\docs\\old\\deep.txt", Meta::file(5, 5)),
        ("R\\music", Meta::dir(6)),
        ("R\\music\\song.mp3", Meta::file(7, 7)),
    ])
}

fn file(name: &str, size: u64, modified: i64) -> Fresh {
    Fresh::new(name, Meta::file(size, modified), Kind::File(None))
}

fn merged_index(old: &Index, relisted: Vec<Relisted>) -> Index {
    merged(old, relisted, NAMES_BUDGET).expect("fits").0
}

#[test]
fn a_relisted_folder_gets_its_fresh_contents_and_keeps_its_subfolders() {
    let old = sample();
    let kept = Fresh::new("old", Meta::dir(32), Kind::Kept(id(&old, "R\\docs\\old")));
    let fresh = vec![file("a.txt", 11, 30), file("b.txt", 1, 31), kept];
    let relisted = vec![Relisted::new(id(&old, "R\\docs"), Meta::dir(20), fresh)];
    let expected = index_of(&[
        ("R", Meta::dir(1)),
        ("R\\docs", Meta::dir(20)),
        ("R\\docs\\a.txt", Meta::file(11, 30)),
        ("R\\docs\\b.txt", Meta::file(1, 31)),
        ("R\\docs\\old", Meta::dir(32)),
        ("R\\docs\\old\\deep.txt", Meta::file(5, 5)),
        ("R\\music", Meta::dir(6)),
        ("R\\music\\song.mp3", Meta::file(7, 7)),
    ]);
    let result = merged_index(&old, relisted);
    assert_eq!(listing(&result), listing(&expected));
}

#[test]
fn folders_missing_from_a_listing_take_their_whole_subtree_along() {
    let old = sample();
    let relisted =
        vec![Relisted::new(id(&old, "R\\docs"), Meta::dir(2), vec![file("a.txt", 10, 3)])];
    let result = merged_index(&old, relisted);
    let paths: Vec<String> = listing(&result).into_iter().map(|entry| entry.0).collect();
    assert_eq!(paths, ["R", "R\\docs", "R\\docs\\a.txt", "R\\music", "R\\music\\song.mp3"]);
}

#[test]
fn a_new_folder_is_grafted_with_its_scanned_subtree() {
    let old = sample();
    let subtree = index_of(&[
        ("scan root", Meta::dir(0)),
        ("scan root\\in", Meta::dir(40)),
        ("scan root\\in\\f.txt", Meta::file(2, 41)),
    ]);
    let fresh = Fresh::new("fresh", Meta::dir(39), Kind::New(Box::new(subtree)));
    let relisted = vec![Relisted::new(id(&old, "R\\music"), Meta::dir(6), vec![fresh])];
    let result = merged_index(&old, relisted);
    let tail: Vec<(String, bool, u64, i64)> =
        listing(&result).into_iter().filter(|entry| entry.0.contains("fresh")).collect();
    assert_eq!(
        tail,
        [
            ("R\\music\\fresh".to_owned(), true, 0, 39),
            ("R\\music\\fresh\\in".to_owned(), true, 0, 40),
            ("R\\music\\fresh\\in\\f.txt".to_owned(), false, 2, 41),
        ]
    );
}

#[test]
fn nested_and_root_relists_apply_and_listings_of_vanished_folders_are_ignored() {
    let old = sample();
    let (docs, music) = (id(&old, "R\\docs"), id(&old, "R\\music"));
    let relisted = vec![
        Relisted::new(
            id(&old, "R"),
            Meta::dir(50),
            vec![Fresh::new("docs", Meta::dir(51), Kind::Kept(docs))],
        ),
        Relisted::new(docs, Meta::dir(52), vec![file("c.txt", 3, 53)]),
        Relisted::new(music, Meta::dir(54), vec![file("ghost.mp3", 1, 55)]),
    ];
    let result = merged_index(&old, relisted);
    let expected = index_of(&[
        ("R", Meta::dir(50)),
        ("R\\docs", Meta::dir(52)),
        ("R\\docs\\c.txt", Meta::file(3, 53)),
    ]);
    assert_eq!(listing(&result), listing(&expected));
}

#[test]
fn a_merge_beyond_the_name_limit_is_an_error() {
    let old = sample();
    assert_eq!(
        merged(&old, Vec::new(), 4).map(|(index, _)| index.len()),
        Err(MergeError::Build(BuildError::Full))
    );
    let (unchanged, renumbering) = merged(&old, Vec::new(), NAMES_BUDGET).expect("fits");
    assert_eq!(listing(&unchanged), listing(&old));
    assert!(
        old.ids()
            .all(|id| renumbering.get(id).is_some_and(|new| unchanged.path(new) == old.path(id)))
    );
}

#[test]
fn kept_folders_must_be_folders_listed_by_their_own_folder() {
    let old = sample();
    let (docs, music) = (id(&old, "R\\docs"), id(&old, "R\\music"));
    for wrong in [id(&old, "R\\music\\song.mp3"), id(&old, "R\\docs\\old")] {
        let fresh = vec![Fresh::new("x", Meta::dir(0), Kind::Kept(wrong))];
        let relisted =
            vec![Relisted::new(if wrong == music { docs } else { music }, Meta::dir(0), fresh)];
        assert_eq!(
            merged(&old, relisted, NAMES_BUDGET).map(|(index, _)| index.len()),
            Err(MergeError::Misplaced)
        );
    }
    let song = id(&old, "R\\music\\song.mp3");
    let fresh = vec![Fresh::new("song.mp3", Meta::dir(0), Kind::Kept(song))];
    let relisted = vec![Relisted::new(music, Meta::dir(0), fresh)];
    assert_eq!(
        merged(&old, relisted, NAMES_BUDGET).map(|(index, _)| index.len()),
        Err(MergeError::Misplaced),
        "a file"
    );
}

#[test]
fn files_keep_their_identity_only_where_they_were_files_of_that_folder() {
    let old = sample();
    let (docs, music) = (id(&old, "R\\docs"), id(&old, "R\\music"));
    let (first, deep, song) = (
        id(&old, "R\\docs\\a.txt"),
        id(&old, "R\\docs\\old\\deep.txt"),
        id(&old, "R\\music\\song.mp3"),
    );
    let fresh = vec![
        Fresh::new("a.txt", Meta::file(1, 1), Kind::File(Some(first))),
        Fresh::new("old", Meta::file(1, 1), Kind::File(Some(id(&old, "R\\docs\\old")))),
        Fresh::new("elsewhere", Meta::file(1, 1), Kind::File(Some(song))),
    ];
    let (result, renumbering) =
        merged(&old, vec![Relisted::new(docs, Meta::dir(2), fresh)], NAMES_BUDGET).expect("fits");
    let path = |old_id| renumbering.get(old_id).map(|new| result.path(new));
    assert_eq!(path(first), Some("R\\docs\\a.txt".to_owned()), "a changed file is still itself");
    assert_eq!(path(id(&old, "R\\docs\\old")), None, "a folder that became a file is new");
    assert_eq!(path(deep), None, "and its contents are gone");
    assert_eq!(path(song), Some("R\\music\\song.mp3".to_owned()), "not claimed by another folder");
    assert_eq!(path(music), Some("R\\music".to_owned()));
}

fn rounds() -> impl Strategy<Value = Vec<Vec<Step>>> {
    let step = (0..4_u8, 0..50_usize, NAMES, 0..9_u64);
    prop::collection::vec(prop::collection::vec(step, 0..6), 1..4)
}

proptest! {
    #[test]
    fn applying_relists_in_rounds_equals_indexing_the_changed_tree(
        names in prop::collection::vec(NAMES, 1..12),
        rounds in rounds()
    ) {
        let mut model = initial(&names);
        let before = model.clone();
        let (index, original) = build(&model, &root());
        let mut snapshot = Snapshot::new(Arc::new(Catalog::new(index)), NAMES_BUDGET);
        let mut removed = BTreeSet::new();
        for round in &rounds {
            let (folders, gone) = changed(&mut model, round);
            removed.extend(gone);
            snapshot = updated(&snapshot, relists(&snapshot, &model, &folders)).expect("applies");
        }
        let (result, renumbering) = compacted(&snapshot, NAMES_BUDGET).expect("fits");
        prop_assert_eq!(listing(&result), listing(&build(&model, &root()).0));
        for (path, &was) in &original {
            let now = renumbering.get(was).map(|new| result.path(new));
            let same_kind = model.get(path).is_some_and(|meta| meta.is_dir() == before[path].is_dir());
            let expected = same_kind.then(|| path.join("\\"));
            if removed.contains(path) {
                prop_assert!(now.is_none() || now == expected, "{:?}", path);
            } else {
                prop_assert_eq!(now, expected, "{:?}", path);
            }
        }
    }
}
#[test]
fn a_listing_cannot_claim_a_file_of_another_folder() {
    let old = sample();
    let (first, music) = (id(&old, "R\\docs\\a.txt"), id(&old, "R\\music"));
    let fresh = vec![Fresh::new("claimed", Meta::file(1, 1), Kind::File(Some(first)))];
    let relisted = vec![Relisted::new(music, Meta::dir(6), fresh)];
    let (result, renumbering) = merged(&old, relisted, NAMES_BUDGET).expect("fits");
    let now = renumbering.get(first).map(|new| result.path(new));
    assert_eq!(now, Some("R\\docs\\a.txt".to_owned()));
}

#[test]
fn merge_errors_explain_themselves() {
    let full = MergeError::from(BuildError::Full);
    assert_eq!(full.to_string(), BuildError::Full.to_string());
    let misplaced = MergeError::Misplaced.to_string();
    assert_eq!(misplaced, "internal error: a kept folder is not in the folder that lists it");
}

fn relisted_docs(count: usize) -> Snapshot {
    let old = sample();
    let docs = id(&old, "R\\docs");
    let fresh: Vec<Fresh> = (0..count).map(|number| file(&format!("f{number}"), 1, 1)).collect();
    let start = Snapshot::new(Arc::new(Catalog::new(old)), NAMES_BUDGET);
    updated(&start, vec![Relisted::new(docs, Meta::dir(2), fresh)]).expect("applies")
}

#[test]
fn a_delta_is_merged_into_a_new_index_once_it_outgrows_its_share() {
    let at_limit = relisted_docs(253);
    assert_eq!(at_limit.delta().sizes().0, 256, "three removed, 253 added, the folder unchanged");
    assert!(!needs_compaction(&at_limit), "a delta of 256 changes stays a delta");
    let (kept, none) = settled(at_limit, NAMES_BUDGET).expect("fits");
    assert!(none.is_none());
    assert_eq!(kept.delta().sizes().0, 256);
    let over = relisted_docs(254);
    assert!(needs_compaction(&over));
    let docs = id(&sample(), "R\\docs");
    let (merged, renumbering) = settled(over, NAMES_BUDGET).expect("fits");
    assert!(renumbering.is_some_and(|moved| moved.get(docs).is_some()));
    assert_eq!(merged.delta().sizes().0, 0);
    assert_eq!(merged.main().index().len(), 4 + 254, "root, docs, music, its song, and the files");
}

#[test]
fn a_listing_of_something_that_is_no_folder_is_ignored() {
    let old = sample();
    let song = id(&old, "R\\music\\song.mp3");
    let start = Snapshot::new(Arc::new(Catalog::new(old.clone())), NAMES_BUDGET);
    let relisted = vec![Relisted::new(song, Meta::file(1, 1), vec![file("inside", 1, 1)])];
    let next = updated(&start, relisted).expect("applies");
    assert_eq!(next.delta().sizes().0, 0);
    assert_eq!(listing(&compacted(&next, NAMES_BUDGET).expect("fits").0), listing(&old));
}

#[test]
fn a_large_index_takes_a_delta_of_one_sixty_fourth_of_its_size() {
    let names: Vec<String> = (0..20_000_u32).map(|number| format!("n{number}")).collect();
    let big = flat_index(names.iter().map(|name| (name.as_str(), Meta::file(0, 0))));
    let top = big.ids().find(|&id| big.parent(id).is_none()).expect("a root");
    let start = Snapshot::new(Arc::new(Catalog::new(big)), NAMES_BUDGET);
    let share = start.main().index().len().div_euclid(64);
    let with = |count: usize| {
        let index = start.main().index();
        let mut fresh: Vec<Fresh> = index
            .ids()
            .filter(|&id| id != top)
            .map(|id| Fresh::new(index.name(id), index.meta(id), Kind::File(Some(id))))
            .collect();
        fresh.extend((0..count).map(|number| file(&format!("x{number}"), 1, 1)));
        updated(&start, vec![Relisted::new(top, start.meta(top), fresh)]).expect("applies")
    };
    assert!(!needs_compaction(&with(share)), "exactly its share stays a delta");
    assert!(needs_compaction(&with(share + 1)));
}

#[test]
fn names_that_would_not_fit_the_merged_index_are_refused_right_away() {
    let mut builder = IndexBuilder::new(14);
    let top = builder.push(None, "\u{212a}\u{212a}\u{212a}\u{212a}", Meta::dir(0)).expect("fits");
    let start = Snapshot::new(Arc::new(Catalog::new(builder.finish())), 14);
    let long = vec![Relisted::new(top, Meta::dir(0), vec![file("abcdefgh", 1, 1)])];
    assert_eq!(
        updated(&start, long).map(|next| next.delta().sizes().0),
        Err(MergeError::Build(BuildError::Full))
    );
    let short = updated(&start, vec![Relisted::new(top, Meta::dir(0), vec![file("a", 1, 1)])])
        .expect("fits");
    assert_eq!(compacted(&short, 14).map(|(index, _)| index.len()), Ok(2));
}

#[test]
fn files_created_and_deleted_again_are_purged_from_the_delta() {
    let old = sample();
    let (docs, song) = (id(&old, "R\\docs"), id(&old, "R\\music\\song.mp3"));
    let start = Snapshot::new(Arc::new(Catalog::new(old)), NAMES_BUDGET);
    let created: Vec<Fresh> =
        (0..5_000_u32).map(|number| file(&format!("t{number}"), 1, 1)).collect();
    let full = updated(&start, vec![Relisted::new(docs, Meta::dir(2), created)]).expect("applies");
    let keep = |name: &str| Fresh::new(name, Meta::file(1, 1), Kind::File(None));
    let emptied = vec![Relisted::new(docs, Meta::dir(2), vec![keep("stays.txt")])];
    let (next, renumbered) = live(&full, emptied, NAMES_BUDGET).expect("fits");
    let moves = renumbered.expect("purged");
    assert_eq!(next.delta().sizes(), (4, 0), "three old entries gone, one file added");
    assert_eq!(moves.get(song), Some(song), "indexed entries keep their ids");
    let stays = next.delta().added().unified(EntryId::from_raw(0));
    assert_eq!(next.path(stays), "R\\docs\\stays.txt");
    assert_eq!(next.delta().added().index().len(), 1, "the dead entries are gone");
    let before = full.delta().added().unified(EntryId::from_raw(0));
    assert_eq!(moves.get(before), None, "a purged entry has no new id");
}

#[test]
fn a_few_dead_entries_stay_until_there_are_enough_to_purge() {
    let old = sample();
    let docs = id(&old, "R\\docs");
    let start = Snapshot::new(Arc::new(Catalog::new(old)), NAMES_BUDGET);
    let created: Vec<Fresh> =
        (0..100_u32).map(|number| file(&format!("t{number}"), 1, 1)).collect();
    let full = updated(&start, vec![Relisted::new(docs, Meta::dir(2), created)]).expect("applies");
    let (next, renumbered) =
        live(&full, vec![Relisted::new(docs, Meta::dir(2), Vec::new())], NAMES_BUDGET)
            .expect("fits");
    assert!(renumbered.is_none());
    assert_eq!(next.delta().sizes(), (3, 100));
}

fn expected_unknown_parent<T>(result: Result<T, MergeError>) {
    assert_eq!(result.err(), Some(MergeError::Build(BuildError::UnknownParent)));
}

#[test]
fn an_entry_whose_folder_is_gone_cannot_be_compacted() {
    let old = sample();
    let mut snapshot = Snapshot::new(Arc::new(Catalog::new(old.clone())), NAMES_BUDGET);
    snapshot.delta_mut().remove(id(&old, "R\\docs"));
    expected_unknown_parent(compacted(&snapshot, NAMES_BUDGET));
}

#[test]
fn an_added_entry_whose_folder_is_gone_cannot_be_purged() {
    let old = sample();
    let mut snapshot = Snapshot::new(Arc::new(Catalog::new(old.clone())), NAMES_BUDGET);
    let top = id(&old, "R");
    let folder = snapshot.delta_mut().added_mut().add(top, "dir", Meta::dir(1)).expect("fits");
    let _file = snapshot.delta_mut().added_mut().add(folder, "in", Meta::file(1, 1)).expect("fits");
    snapshot.delta_mut().remove(folder);
    expected_unknown_parent(purged(snapshot));
}

#[test]
fn a_delta_that_outgrew_its_share_cannot_be_merged_beyond_the_name_limit() {
    let outgrown = relisted_docs(254);
    assert_eq!(
        settled(outgrown, 4).map(|(snapshot, _)| snapshot.delta().sizes()),
        Err(MergeError::Build(BuildError::Full))
    );
}

#[test]
fn a_grafted_folder_beyond_the_name_limit_is_refused() {
    let mut builder = IndexBuilder::new(14);
    let top = builder.push(None, "\u{212a}\u{212a}\u{212a}\u{212a}", Meta::dir(0)).expect("fits");
    let start = Snapshot::new(Arc::new(Catalog::new(builder.finish())), 14);
    let subtree = index_of(&[("x", Meta::dir(0))]);
    let long = Fresh::new("abcdefgh", Meta::dir(0), Kind::New(Box::new(subtree)));
    assert_eq!(
        updated(&start, vec![Relisted::new(top, Meta::dir(0), vec![long])])
            .map(|next| next.delta().sizes().0),
        Err(MergeError::Build(BuildError::Full))
    );
}
