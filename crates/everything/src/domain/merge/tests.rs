use alloc::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use super::{Fresh, Kind, MergeError, Relisted, merged};
use crate::domain::index::{BuildError, EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta};
use crate::test_support::index_of;

type Listing = Vec<(String, bool, u64, i64)>;
type Model = BTreeMap<Vec<String>, Meta>;

fn listing(index: &Index) -> Listing {
    let mut all: Listing = index
        .ids()
        .map(|id| {
            let meta = index.meta(id);
            (index.path(id), meta.is_dir(), meta.size(), meta.modified())
        })
        .collect();
    all.sort();
    all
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
    merged(old, relisted, MAX_NAME_BYTES).expect("fits").0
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
    let fresh = Fresh::new("fresh", Meta::dir(39), Kind::New(subtree));
    let relisted = vec![Relisted::new(id(&old, "R\\music"), Meta::dir(6), vec![fresh])];
    let result = merged_index(&old, relisted);
    let tail: Listing =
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
        ("R\\docs", Meta::dir(51)),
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
    let (unchanged, renumbering) = merged(&old, Vec::new(), MAX_NAME_BYTES).expect("fits");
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
            merged(&old, relisted, MAX_NAME_BYTES).map(|(index, _)| index.len()),
            Err(MergeError::Misplaced)
        );
    }
    let song = id(&old, "R\\music\\song.mp3");
    let fresh = vec![Fresh::new("song.mp3", Meta::dir(0), Kind::Kept(song))];
    let relisted = vec![Relisted::new(music, Meta::dir(0), fresh)];
    assert_eq!(
        merged(&old, relisted, MAX_NAME_BYTES).map(|(index, _)| index.len()),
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
        merged(&old, vec![Relisted::new(docs, Meta::dir(2), fresh)], MAX_NAME_BYTES).expect("fits");
    let path = |old_id| renumbering.get(old_id).map(|new| result.path(new));
    assert_eq!(path(first), Some("R\\docs\\a.txt".to_owned()), "a changed file is still itself");
    assert_eq!(path(id(&old, "R\\docs\\old")), None, "a folder that became a file is new");
    assert_eq!(path(deep), None, "and its contents are gone");
    assert_eq!(path(song), Some("R\\music\\song.mp3".to_owned()), "not claimed by another folder");
    assert_eq!(path(music), Some("R\\music".to_owned()));
}

fn build(model: &Model, root: &[String]) -> (Index, BTreeMap<Vec<String>, EntryId>) {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let mut ids = BTreeMap::new();
    for (path, meta) in model.range(root.to_vec()..).take_while(|(path, _)| path.starts_with(root))
    {
        let parent = path.split_last().and_then(|(_, folder)| ids.get(folder).copied());
        let name = path.last().expect("named");
        let pushed = builder.push(parent, name, *meta).expect("fits");
        let _previous = ids.insert(path.clone(), pushed);
    }
    (builder.finish(), ids)
}

fn folders(model: &Model) -> Vec<Vec<String>> {
    model.iter().filter(|(_, meta)| meta.is_dir()).map(|(path, _)| path.clone()).collect()
}

fn parent_of(path: &[String]) -> Vec<String> {
    path.split_last().map_or_else(Vec::new, |(_, folder)| folder.to_vec())
}

fn pick<T>(items: &[T], choice: usize) -> &T
where
    T: Clone,
{
    &items[choice.rem_euclid(items.len())]
}

fn apply(model: &mut Model, changed: &mut BTreeSet<Vec<String>>, step: &(u8, usize, String, u64)) {
    let (kind, choice, name, size) = step;
    let folders = folders(model);
    let entries: Vec<Vec<String>> = model.keys().filter(|path| path.len() > 1).cloned().collect();
    let modified = i64::try_from(*size).expect("small");
    match kind {
        0 | 1 => {
            let folder = pick(&folders, *choice).clone();
            let path = [folder.clone(), vec![name.clone()]].concat();
            if model.contains_key(&path) {
                return;
            }
            let _changed: bool = changed.insert(folder);
            if *kind == 0 {
                let _new: Option<Meta> = model.insert(path, Meta::file(*size, modified));
            } else {
                let _new: Option<Meta> = model.insert(path.clone(), Meta::dir(modified));
                let inner = [path.clone(), vec!["inner".to_owned()]].concat();
                let _inner: Option<Meta> = model.insert(inner, Meta::file(1, 1));
                let _listed: bool = changed.insert(path);
            }
        }
        _ if entries.is_empty() => {}
        2 => {
            let gone = pick(&entries, *choice).clone();
            model.retain(|path, _| !path.starts_with(&gone));
            let _changed: bool = changed.insert(parent_of(&gone));
        }
        _ => {
            let target = pick(&entries, *choice).clone();
            if model[&target].is_dir() {
                return;
            }
            let _old: Option<Meta> = model.insert(target.clone(), Meta::file(*size, modified));
            let _changed: bool = changed.insert(parent_of(&target));
        }
    }
}

fn relisted(
    old: &BTreeMap<Vec<String>, EntryId>,
    before: &Model,
    after: &Model,
    folder: &[String],
) -> Vec<Fresh> {
    after
        .iter()
        .filter(|(path, _)| parent_of(path) == folder)
        .map(|(path, meta)| {
            let name = path.last().expect("named").as_str();
            let kind = if !meta.is_dir() {
                Kind::File(old.get(path).copied())
            } else if before.get(path).is_some_and(|was| was.is_dir()) {
                Kind::Kept(old[path])
            } else {
                Kind::New(build(after, path).0)
            };
            Fresh::new(name, *meta, kind)
        })
        .collect()
}

proptest! {
    #[test]
    fn merging_relisted_folders_equals_indexing_the_changed_tree(
        names in prop::collection::vec("[a-d]{1,2}", 1..12),
        steps in prop::collection::vec((0..4_u8, 0..50_usize, "[a-e]{1,2}", 0..9_u64), 0..12)
    ) {
        let mut before: Model = BTreeMap::from([(vec!["R".to_owned()], Meta::dir(0))]);
        for (position, name) in names.iter().enumerate() {
            let parent = pick(&folders(&before), position).clone();
            let path = [parent, vec![name.clone()]].concat();
            let meta = if position.rem_euclid(3) == 0 { Meta::file(1, 1) } else { Meta::dir(2) };
            let _kept: &mut Meta = before.entry(path).or_insert(meta);
        }
        let (old, old_ids) = build(&before, &["R".to_owned()]);
        let mut after = before.clone();
        let mut changed = BTreeSet::new();
        for step in &steps {
            apply(&mut after, &mut changed, step);
        }
        let updates: Vec<Relisted> = changed
            .iter()
            .filter(|folder| before.get(*folder).is_some_and(|meta| meta.is_dir()))
            .filter(|folder| after.get(*folder).is_some_and(|meta| meta.is_dir()))
            .map(|folder| Relisted::new(old_ids[folder], after[folder], relisted(&old_ids, &before, &after, folder)))
            .collect();
        let (result, renumbering) = merged(&old, updates, MAX_NAME_BYTES).expect("fits");
        prop_assert_eq!(listing(&result), listing(&build(&after, &["R".to_owned()]).0));
        for (path, &was) in &old_ids {
            let same_kind = after.get(path).is_some_and(|meta| meta.is_dir() == before[path].is_dir());
            let now = renumbering.get(was).map(|new| result.path(new));
            prop_assert_eq!(now, same_kind.then(|| path.join("\\")), "{:?}", path);
        }
    }
}

#[test]
fn a_listing_cannot_claim_a_file_of_another_folder() {
    let old = sample();
    let (first, music) = (id(&old, "R\\docs\\a.txt"), id(&old, "R\\music"));
    let fresh = vec![Fresh::new("claimed", Meta::file(1, 1), Kind::File(Some(first)))];
    let relisted = vec![Relisted::new(music, Meta::dir(6), fresh)];
    let (result, renumbering) = merged(&old, relisted, MAX_NAME_BYTES).expect("fits");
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
