use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
};

use super::{Entry, Listing, empty_or, ended, list, search_pattern};
use crate::test_support::{dated_then_changed, junction, tree, verbatim, write_file};

// Reparse tags as winnt.h defines them.
const IO_REPARSE_TAG_CLOUD: u32 = 0x9000_001A;
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;

fn found(attributes: u32, reparse_tag: u32, modified: u64) -> Entry {
    Entry { attributes, created: modified, modified, name: String::new(), reparse_tag, size: 0 }
}

fn pattern(folder: &str) -> String {
    let units = search_pattern(Path::new(folder));
    String::from_utf16_lossy(units.split_last().map_or(&[], |(_, text)| text))
}

fn names(folder: &Path) -> Vec<String> {
    let (_, entries) = list(folder).expect("listed").into_parts();
    let mut names: Vec<String> = entries.iter().map(|entry| entry.name().to_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_folders_entries_are_searched_by_its_verbatim_path() {
    assert_eq!(pattern(r"C:\Data"), r"\\?\C:\Data\*");
    assert_eq!(pattern(r"C:\"), r"\\?\C:\*");
}

#[test]
fn a_listing_holds_the_entries_and_the_folders_own_entry_apart() {
    let dir = tree(&["data/a.txt", "data/sub/b.txt"]);
    write_file(&dir.path().join("data").join("a.txt"), b"abc");
    let (own, entries) = list(&dir.path().join("data")).expect("listed").into_parts();
    assert_eq!(own.as_ref().map(Entry::name), Some("."));
    assert!(own.is_some_and(|entry| entry.is_directory()));
    let found: Vec<(&str, bool, bool, u64)> = entries
        .iter()
        .map(|entry| (entry.name(), entry.is_directory(), entry.is_link(), entry.size()))
        .collect();
    assert!(found.contains(&("a.txt", false, false, 3)), "{found:?}");
    assert!(found.contains(&("sub", true, false, 0)), "{found:?}");
    assert_eq!(found.len(), 2, "no ..");
}

// The parent's copy usually lags behind here, but any process that opens the folder, such as a
// virus scanner, refreshes it, so only the folder's own entry is compared.
#[test]
fn the_own_entry_holds_the_folders_current_date() {
    let dir = tree(&["data/X/old.txt"]);
    let folder = dir.path().join("data").join("X");
    dated_then_changed(&folder);
    let (own, _) = list(&folder).expect("listed").into_parts();
    let current = fs::metadata(&folder).expect("exists").modified().expect("dated");
    let seconds = current.duration_since(UNIX_EPOCH).expect("after 1970").as_secs();
    assert_eq!(own.map(|entry| entry.modified_seconds()), i64::try_from(seconds).ok());
    assert!(seconds > 1_577_836_800, "the change moved the date on");
}

#[test]
fn names_ending_in_a_dot_and_long_paths_are_listed_as_they_are() {
    let dir = tree(&["data/plain.txt"]);
    let dotted = dir.path().join("data.");
    fs::create_dir_all(verbatim(&dotted)).expect("a folder named with a final dot");
    write_file(&verbatim(&dotted.join("inside.txt")), b"x");
    assert_eq!(names(&dotted), ["inside.txt"]);
    assert_eq!(names(dir.path()), ["data", "data."]);
    let deep = (0..40_u32)
        .fold(dir.path().to_path_buf(), |path, level| path.join(format!("level{level:02}")));
    write_file(&deep.join("deep.txt"), b"x");
    assert!(deep.as_os_str().len() > 300);
    assert_eq!(names(&deep), ["deep.txt"]);
}

#[test]
fn junctions_are_links_and_missing_folders_are_errors() {
    let dir = tree(&["data/real/inner.txt"]);
    junction(&dir.path().join("data").join("link"), &dir.path().join("data").join("real"));
    let (_, entries) = list(&dir.path().join("data")).expect("listed").into_parts();
    let link = entries.iter().find(|entry| entry.name() == "link").expect("listed");
    assert!(link.is_link() && link.is_directory());
    let missing = list(&dir.path().join("missing")).expect_err("no such folder");
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    drop(list(&dir.path().join("data").join("real").join("inner.txt")).expect_err("a file"));
}

#[test]
fn only_the_expected_end_of_a_search_is_not_an_error() {
    let raw = io::Error::from_raw_os_error;
    assert!(empty_or(raw(2)).is_ok_and(|listing| listing.into_parts().1.is_empty()));
    drop(empty_or(raw(5)).expect_err("access denied"));
    drop(ended(raw(18), Listing::default()).expect("the last entry was read"));
    drop(ended(raw(5), Listing::default()).expect_err("access denied"));
}

#[test]
fn only_reparse_points_that_name_another_place_are_links() {
    let folder = FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT;
    assert!(found(folder, IO_REPARSE_TAG_MOUNT_POINT, 0).is_link(), "a junction");
    assert!(found(folder, IO_REPARSE_TAG_SYMLINK, 0).is_link(), "a symbolic link");
    assert!(!found(folder, IO_REPARSE_TAG_CLOUD, 0).is_link(), "a OneDrive placeholder");
    assert!(!found(FILE_ATTRIBUTE_DIRECTORY, IO_REPARSE_TAG_MOUNT_POINT, 0).is_link(), "no point");
}

#[test]
fn file_times_count_from_1601_and_floor_to_whole_seconds() {
    let at = |modified: u64| found(0, 0, modified);
    assert_eq!(at(116_444_736_000_000_000).modified_seconds(), 0);
    assert_eq!(at(116_444_736_000_000_000 - 1).modified_seconds(), -1);
    assert_eq!(at(0).modified_seconds(), -11_644_473_600);
    assert_eq!(at(116_444_736_000_000_000 + 25_000_000).modified_seconds(), 2);
}
