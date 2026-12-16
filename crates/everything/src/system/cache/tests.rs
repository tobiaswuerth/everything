use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};

use super::{CacheError, IndexCache, Problem, Reader, write_index};
use crate::domain::index::{EntryId, Index, IndexBuilder, Meta, NAMES_BUDGET};
use crate::system::data_dir::{random_suffix, resolve};
use crate::system::store::SettingsStore;
use crate::test_support::{tree, write_file};

const KEY: &str = "1\n7:C:\\Data\n0\n0";

type Listing = Vec<(Option<u32>, String, Meta)>;

// Fails the write that has this number, and accepts every other.
struct Failing {
    fails: usize,
    seen: usize,
}

impl Write for Failing {
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.seen = self.seen.saturating_add(1);
        if self.seen == self.fails { Err(io::Error::other("full")) } else { Ok(buf.len()) }
    }
}

fn sample() -> Index {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let made = Meta::dir(1_700_000_000).with_created(1_600_000_000);
    let root = builder.push(None, "C:\\Data", made).expect("fits");
    let docs = builder.push(Some(root), "Dokumente", Meta::dir(-5).with_created(-7)).expect("fits");
    let name = "\u{dc}n\u{ef}c\u{f6}d\u{e9} \u{62a5}\u{544a}.txt";
    let _file = builder.push(Some(docs), name, Meta::file(u64::MAX, i64::MIN)).expect("fits");
    let _bin = builder.push(Some(root), "a.bin", Meta::file(1234, i64::MAX)).expect("fits");
    let _drive = builder.push(None, "D:", Meta::dir(0)).expect("fits");
    builder.finish()
}

fn tiny() -> Index {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let root = builder.push(None, "R", Meta::dir(0)).expect("fits");
    let _child = builder.push(Some(root), "x", Meta::file(1, 2)).expect("fits");
    builder.finish()
}

fn one_child(root: &str, child: &str, meta: Meta) -> Index {
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let parent = builder.push(None, root, meta).expect("fits");
    let _child = builder.push(Some(parent), child, Meta::file(1, 2)).expect("fits");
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
    loaded(cache, NAMES_BUDGET).expect_err("damaged").to_string()
}

#[test]
fn a_saved_index_loads_back_unchanged() {
    let index = sample();
    let unreadable = vec!["C:\\Data\\locked".to_owned(), "\u{5831}".to_owned()];
    let (_dir, cache, _path) = saved(&index, &unreadable);
    assert_eq!(loaded(&cache, NAMES_BUDGET).expect("loads"), Some((listing(&index), unreadable)));
    let empty = Index::empty();
    let (_other, nothing, _) = saved(&empty, &[]);
    assert_eq!(loaded(&nothing, NAMES_BUDGET).expect("loads"), Some((Vec::new(), Vec::new())));
}

#[test]
fn a_missing_file_another_key_or_another_version_loads_nothing() {
    let dir = tree(&[]);
    let missing = IndexCache::in_dir(dir.path());
    assert_eq!(loaded(&missing, NAMES_BUDGET).expect("no file"), None);
    let (_dir, cache, path) = saved(&sample(), &[]);
    assert_eq!(cache.load("0\n0\n0", NAMES_BUDGET).expect("other key").map(drop), None);
    corrupted(&path, 16, &3_u32.to_le_bytes());
    assert_eq!(loaded(&cache, NAMES_BUDGET).expect("other version"), None);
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
        (header.saturating_add(28), &[7], "an entry has an unknown kind"),
        (header.saturating_add(33), &[0xFF], "a name is not valid UTF-8"),
        (header.saturating_add(34), &1_u32.to_le_bytes(), "an entry comes before its folder"),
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
fn entries_with_impossible_names_or_inside_a_file_are_reported_as_damaged() {
    let cases = [
        ("R", "", Meta::dir(0), "an entry has an invalid name"),
        ("R", "a\\b", Meta::dir(0), "an entry has an invalid name"),
        ("R", "a/b", Meta::dir(0), "an entry has an invalid name"),
        ("R", "a\0b", Meta::dir(0), "an entry has an invalid name"),
        ("", "x", Meta::dir(0), "an entry has an invalid name"),
        ("C:\\Data\0", "x", Meta::dir(0), "an entry has an invalid name"),
        ("R", "x", Meta::file(0, 0), "an entry is inside a file"),
    ];
    for (root, child, meta, expected) in cases {
        let (_dir, cache, path) = saved(&one_child(root, child, meta), &[]);
        let message = damage(&cache);
        assert!(message.contains(expected), "{root:?} {child:?}: {message}");
        assert!(message.contains(&path.display().to_string()), "{message}");
    }
    let (_dir, cache, _path) = saved(&one_child("\\\\server\\share/docs", "x", Meta::dir(0)), &[]);
    assert!(loaded(&cache, NAMES_BUDGET).expect("roots are full paths").is_some());
}

#[test]
fn an_index_saved_after_its_data_folder_was_deleted_makes_the_folder_again_with_its_marker() {
    let appdata = tree(&[]);
    let dir = resolve(appdata.path(), &mut random_suffix).expect("resolves");
    fs::remove_dir_all(&dir).expect("the user deletes it");
    IndexCache::in_dir(&dir).save(KEY, &tiny(), &[]).expect("saves");
    assert_eq!(resolve(appdata.path(), &mut random_suffix).expect("found again"), dir);
}

#[test]
fn an_index_written_by_version_0_2_0_loads_unchanged() {
    let (index, unreadable) = released(
        include_bytes!("../store/fixtures/settings-0.2.0.toml"),
        include_bytes!("fixtures/index-0.2.0.bin"),
    );
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let data = builder.push(None, "D:\\Data", Meta::dir(1_700_000_000)).expect("fits");
    let docs = builder.push(Some(data), "docs", Meta::dir(1_700_000_100)).expect("fits");
    let _report =
        builder.push(Some(docs), "report.txt", Meta::file(1234, 1_700_000_200)).expect("fits");
    let name = "\u{dc}bersicht \u{62a5}\u{544a}.md";
    let _unicode = builder.push(Some(docs), name, Meta::file(0, -5)).expect("fits");
    let archive = builder.push(None, "E:\\Archive", Meta::dir(1_600_000_000)).expect("fits");
    let _zip =
        builder.push(Some(archive), "old.zip", Meta::file(u64::MAX, i64::MAX)).expect("fits");
    assert_eq!(listing(&index), listing(&builder.finish()));
    assert_eq!(unreadable, ["D:\\Data\\locked"]);
}

#[test]
fn an_index_written_by_version_0_4_0_loads_unchanged() {
    let (index, unreadable) = released(
        include_bytes!("../store/fixtures/settings-0.4.0.toml"),
        include_bytes!("fixtures/index-0.4.0.bin"),
    );
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let root = "C:\\Users\\Example\\\u{dc}bersicht";
    let users = builder.push(None, root, Meta::dir(1_760_000_000)).expect("fits");
    let photos = builder.push(Some(users), "Fotos 2026", Meta::dir(1_760_000_100)).expect("fits");
    let photo = Meta::file(0x0040_0000, 1_760_000_200);
    let _jpg = builder.push(Some(photos), "\u{65e5}\u{672c}.jpg", photo).expect("fits");
    let _dot =
        builder.push(Some(photos), "trailing dot.", Meta::file(1, 1_760_000_300)).expect("fits");
    let drive = builder.push(None, "F:\\", Meta::dir(0)).expect("fits");
    let _image =
        builder.push(Some(drive), "disk.img", Meta::file(u64::MAX, i64::MIN)).expect("fits");
    assert_eq!(listing(&index), listing(&builder.finish()));
    assert_eq!(unreadable, ["F:\\System Volume Information"]);
}

#[test]
fn an_index_written_by_version_0_5_0_loads_unchanged_with_no_creation_times() {
    let (index, unreadable) = released(
        include_bytes!("../store/fixtures/settings-0.5.0.toml"),
        include_bytes!("fixtures/index-0.5.0.bin"),
    );
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let root = "C:\\Users\\Example\\Projekte";
    let projects = builder.push(None, root, Meta::dir(1_765_000_000)).expect("fits");
    let pushed = builder.push(Some(projects), "Webseite \u{e9}t\u{e9}", Meta::dir(1_765_000_100));
    let site = pushed.expect("fits");
    let page = Meta::file(6144, 1_765_000_200);
    let _page = builder.push(Some(site), "index.html", page).expect("fits");
    let _plain =
        builder.push(Some(site), "LICENSE", Meta::file(1071, 1_765_000_300)).expect("fits");
    let drive = builder.push(None, "E:\\", Meta::dir(0)).expect("fits");
    let movie = Meta::file(u64::MAX, -7);
    let _movie = builder.push(Some(drive), "\u{6620}\u{753b}.mkv", movie).expect("fits");
    assert_eq!(listing(&index), listing(&builder.finish()));
    assert!(index.ids().all(|id| index.meta(id).created() == 0), "unknown until the next scan");
    assert_eq!(unreadable, ["E:\\System Volume Information"]);
}

#[test]
fn an_index_written_by_version_0_7_0_loads_unchanged_with_its_creation_times() {
    let (index, unreadable) = released(
        include_bytes!("../store/fixtures/settings-0.7.0.toml"),
        include_bytes!("fixtures/index-0.7.0.bin"),
    );
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let root = "C:\\Users\\Example\\Dokumente";
    let made = Meta::dir(1_765_500_000).with_created(1_700_000_000);
    let docs = builder.push(None, root, made).expect("fits");
    let folder = Meta::dir(1_765_500_100).with_created(1_700_000_100);
    let letters = builder.push(Some(docs), "Briefe \u{e4}\u{f6}\u{fc}", folder).expect("fits");
    let reply = Meta::file(20_480, 1_765_500_200).with_created(1_765_400_000);
    let _reply = builder.push(Some(letters), "Antwort.docx", reply).expect("fits");
    let letter = Meta::file(0, -3).with_created(-4);
    let _letter = builder.push(Some(letters), "\u{4e66}\u{4fe1}.txt", letter).expect("fits");
    let drive = builder.push(None, "G:\\", Meta::dir(0)).expect("fits");
    let backup = Meta::file(u64::MAX, i64::MAX).with_created(i64::MIN);
    let _backup = builder.push(Some(drive), "backup.7z", backup).expect("fits");
    let expected = builder.finish();
    assert_eq!(listing(&index), listing(&expected));
    let created = |of: &Index| of.ids().map(|id| of.meta(id).created()).collect::<Vec<_>>();
    assert_eq!(created(&index), created(&expected));
    assert_eq!(unreadable, ["G:\\System Volume Information"]);
}
// The index and unreadable folders loaded from the files an earlier release wrote.
fn released(settings: &[u8], index: &[u8]) -> (Index, Vec<String>) {
    let dir = tree(&[]);
    write_file(&dir.path().join("settings.toml"), settings);
    write_file(&dir.path().join("index.bin"), index);
    let key = SettingsStore::in_dir(dir.path()).load().expect("settings load").scan_key();
    let report = IndexCache::in_dir(dir.path()).load(&key, NAMES_BUDGET).expect("index loads");
    report.expect("made for these settings").into_parts()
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

#[test]
fn a_write_that_fails_at_any_step_is_an_error() {
    let index = sample();
    let unreadable = ["C:\\Data\\locked".to_owned()];
    let mut whole = Failing { fails: 0, seen: 0 };
    write_index(&mut whole, KEY, &index, &unreadable).expect("writes");
    assert!(whole.seen > 20, "{}", whole.seen);
    for number in 1..=whole.seen {
        let mut output = Failing { fails: number, seen: 0 };
        let outcome = write_index(&mut output, KEY, &index, &unreadable);
        assert!(outcome.is_err(), "write {number} of {}", whole.seen);
    }
}

fn lying(bytes: &[u8]) -> (tempfile::TempDir, Reader) {
    let dir = tree(&[]);
    let path = dir.path().join("short.bin");
    write_file(&path, bytes);
    let input = BufReader::new(File::open(&path).expect("opens"));
    (dir, Reader { buffer: Vec::new(), input, remaining: u64::MAX, version: 0 })
}

#[test]
fn a_file_that_ends_earlier_than_when_it_was_opened_is_an_io_error() {
    let (_number, mut number) = lying(&[1, 2]);
    assert!(matches!(number.u32(), Err(Problem::Io(_))));
    let (_text, mut text) = lying(&[9, 0, 0, 0, b'a']);
    assert!(matches!(text.text(), Err(Problem::Io(_))));
}

#[test]
fn an_index_written_by_version_1_0_0_loads_unchanged() {
    let (index, unreadable) = released(
        include_bytes!("../store/fixtures/settings-1.0.0.toml"),
        include_bytes!("fixtures/index-1.0.0.bin"),
    );
    let mut builder = IndexBuilder::new(NAMES_BUDGET);
    let root = Meta::dir(1_766_000_000).with_created(1_710_000_000);
    let pictures = builder.push(None, "C:\\Users\\Example\\Bilder", root).expect("fits");
    let folder = Meta::dir(1_766_000_100).with_created(1_766_000_050);
    let trip = builder.push(Some(pictures), "Reise \u{e9}t\u{e9} 2026", folder).expect("fits");
    let photo = Meta::file(3_145_728, 1_766_000_200).with_created(1_766_000_150);
    let _photo = builder.push(Some(trip), "\u{6d77}.png", photo).expect("fits");
    let dot = Meta::file(0, -9).with_created(-10);
    let _dot = builder.push(Some(trip), "notes.", dot).expect("fits");
    let drive = builder.push(None, "H:\\", Meta::dir(0)).expect("fits");
    let archive = Meta::file(u64::MAX, i64::MAX).with_created(i64::MIN);
    let _archive = builder.push(Some(drive), "archive.tar", archive).expect("fits");
    let expected = builder.finish();
    assert_eq!(listing(&index), listing(&expected));
    let created = |of: &Index| of.ids().map(|id| of.meta(id).created()).collect::<Vec<_>>();
    assert_eq!(created(&index), created(&expected));
    assert_eq!(unreadable, ["H:\\System Volume Information"]);
}
