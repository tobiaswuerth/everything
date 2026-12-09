use std::fs;
use std::path::{Path, PathBuf};

use super::{CacheError, IndexCache};
use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta};
use crate::test_support::{tree, write_file};

const KEY: &str = "1\n7:C:\\Data\n0\n0";

type Listing = Vec<(Option<u32>, String, Meta)>;

fn sample() -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let root = builder.push(None, "C:\\Data", Meta::dir(1_700_000_000)).expect("fits");
    let docs = builder.push(Some(root), "Dokumente", Meta::dir(-5)).expect("fits");
    let name = "\u{dc}n\u{ef}c\u{f6}d\u{e9} \u{62a5}\u{544a}.txt";
    let _file = builder.push(Some(docs), name, Meta::file(u64::MAX, i64::MIN)).expect("fits");
    let _bin = builder.push(Some(root), "a.bin", Meta::file(1234, i64::MAX)).expect("fits");
    let _drive = builder.push(None, "D:", Meta::dir(0)).expect("fits");
    builder.finish()
}

fn tiny() -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let root = builder.push(None, "R", Meta::dir(0)).expect("fits");
    let _child = builder.push(Some(root), "x", Meta::file(1, 2)).expect("fits");
    builder.finish()
}

fn listing(index: &Index) -> Listing {
    index
        .ids()
        .map(|id| (index.parent(id).map(EntryId::raw), index.name(id).to_owned(), index.meta(id)))
        .collect()
}

fn saved(index: &Index, unreadable: &[String]) -> (tempfile::TempDir, IndexCache, PathBuf) {
    let dir = tree(&[]);
    let cache = IndexCache::in_dir(&dir.path().join("appdata"));
    cache.save(KEY, index, unreadable).expect("saves");
    let path = dir.path().join("appdata").join("index.bin");
    (dir, cache, path)
}

fn loaded(cache: &IndexCache, limit: u32) -> Result<Option<(Listing, Vec<String>)>, CacheError> {
    cache.load(KEY, limit).map(|found| {
        found.map(|report| {
            let (index, unreadable) = report.into_parts();
            (listing(&index), unreadable)
        })
    })
}

fn corrupted(path: &Path, offset: usize, bytes: &[u8]) {
    let mut content = fs::read(path).expect("saved file");
    content
        .splice(offset..offset.saturating_add(bytes.len()), bytes.iter().copied())
        .for_each(drop);
    write_file(path, &content);
}

fn damage(cache: &IndexCache) -> String {
    loaded(cache, MAX_NAME_BYTES).expect_err("damaged").to_string()
}

#[test]
fn a_saved_index_loads_back_unchanged() {
    let index = sample();
    let unreadable = vec!["C:\\Data\\locked".to_owned(), "\u{5831}".to_owned()];
    let (_dir, cache, _path) = saved(&index, &unreadable);
    assert_eq!(loaded(&cache, MAX_NAME_BYTES).expect("loads"), Some((listing(&index), unreadable)));
    let empty = Index::empty();
    let (_other, nothing, _) = saved(&empty, &[]);
    assert_eq!(loaded(&nothing, MAX_NAME_BYTES).expect("loads"), Some((Vec::new(), Vec::new())));
}

#[test]
fn a_missing_file_another_key_or_another_version_loads_nothing() {
    let dir = tree(&[]);
    let missing = IndexCache::in_dir(dir.path());
    assert_eq!(loaded(&missing, MAX_NAME_BYTES).expect("no file"), None);
    let (_dir, cache, path) = saved(&sample(), &[]);
    assert_eq!(cache.load("0\n0\n0", MAX_NAME_BYTES).expect("other key").map(drop), None);
    corrupted(&path, 16, &2_u32.to_le_bytes());
    assert_eq!(loaded(&cache, MAX_NAME_BYTES).expect("other version"), None);
}

#[test]
fn a_file_cut_short_anywhere_is_reported_as_damaged() {
    let (_dir, cache, path) = saved(&sample(), &["C:\\Data\\locked".to_owned()]);
    let whole = fs::read(&path).expect("saved");
    for length in 0..whole.len() {
        write_file(&path, &whole[..length]);
        let message = damage(&cache);
        assert!(message.contains("is damaged (it ends early)"), "{length}: {message}");
    }
    write_file(&path, &[whole.as_slice(), b"!"].concat());
    assert!(damage(&cache).contains("bytes after its last entry"));
}

#[test]
fn corrupt_entries_are_reported_instead_of_trusted() {
    let header = KEY.len().saturating_add(32);
    let cases: [(usize, &[u8], &str); 6] = [
        (0, b"not an index....", "it is not an index file"),
        (header.saturating_sub(4), &u32::MAX.to_le_bytes(), "it ends early"),
        (header.saturating_add(20), &[7], "an entry has an unknown kind"),
        (header.saturating_add(25), &[0xFF], "a name is not valid UTF-8"),
        (header.saturating_add(26), &1_u32.to_le_bytes(), "an entry comes before its folder"),
        (header.saturating_sub(8), &u32::MAX.to_le_bytes(), "it ends early"),
    ];
    for (offset, bytes, expected) in cases {
        let (_dir, cache, path) = saved(&tiny(), &[]);
        corrupted(&path, offset, bytes);
        let message = damage(&cache);
        assert!(message.contains(expected), "{offset}: {message}");
        assert!(message.contains(&path.display().to_string()), "{message}");
    }
    let (_dir, cache, _path) = saved(&tiny(), &[]);
    let message = loaded(&cache, 1).expect_err("names over the limit").to_string();
    assert!(message.contains("its names do not fit"), "{message}");
}

#[test]
fn a_cache_that_cannot_be_read_or_written_is_an_error() {
    let dir = tree(&[]);
    let blocked = dir.path().join("appdata").join("index.bin");
    fs::create_dir_all(&blocked).expect("a folder in its place");
    let cache = IndexCache::in_dir(&dir.path().join("appdata"));
    assert!(damage(&cache).starts_with("could not access "));
    let error = cache.save(KEY, &tiny(), &[]).expect_err("blocked");
    assert!(error.to_string().starts_with("could not access "), "{error}");
    let left: Vec<_> = fs::read_dir(dir.path().join("appdata")).expect("listed").collect();
    assert_eq!(left.len(), 1, "no temporary file is left behind");
}
