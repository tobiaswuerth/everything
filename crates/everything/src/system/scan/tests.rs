use core::slice;
use core::time::Duration;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::{
    Child, Listing, Progress, Root, ScanError, ScanReport, assemble, meta_of, readable, root_name,
    scan, unix_seconds,
};
use crate::domain::filter::ExcludeRules;
use crate::domain::index::{BuildError, Meta, NAMES_BUDGET};
use crate::system::win32;
use crate::test_support::{
    Locked, dated_then_changed, hidden, set_times, tree, verbatim, write_file, write_tree,
};

pub(super) fn rules(names: &[&str], paths: &[String]) -> ExcludeRules {
    let owned: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    ExcludeRules::new(&owned, paths).expect("valid rules")
}

pub(super) fn run(roots: &[PathBuf], rules: &ExcludeRules) -> ScanReport {
    scan(roots, rules, &Progress::default(), NAMES_BUDGET).expect("scan succeeds")
}

pub(super) fn relative(report: ScanReport, root: &Path) -> (Vec<(String, Meta)>, Vec<String>) {
    let (index, unreadable) = report.into_parts();
    let prefix = root_name(root);
    let mut entries: Vec<(String, Meta)> = index
        .ids()
        .map(|id| (index.path(id).replacen(&prefix, "<root>", 1), index.meta(id)))
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    (entries, unreadable)
}

fn paths_of(entries: &[(String, Meta)]) -> Vec<&str> {
    entries.iter().map(|entry| entry.0.as_str()).collect()
}

#[test]
fn every_file_and_folder_below_a_root_is_indexed() {
    let root = tree(&["docs/report.txt", "docs/empty/", "top.md"]);
    let (entries, unreadable) =
        relative(run(&[root.path().to_path_buf()], &rules(&[], &[])), root.path());
    assert_eq!(
        paths_of(&entries),
        [
            "<root>",
            "<root>\\docs",
            "<root>\\docs\\empty",
            "<root>\\docs\\report.txt",
            "<root>\\top.md"
        ]
    );
    assert!(entries[1].1.is_dir());
    assert_eq!(entries[3].1.size(), 15);
    assert!(!entries[3].1.is_dir());
    assert!(entries[3].1.modified() > 1_600_000_000);
    assert_eq!(unreadable.len(), 0);
}

#[test]
fn excluded_names_prune_whole_subtrees() {
    let root = tree(&["app/.venv/lib/site.py", "app/main.py", "app/.VENV.txt"]);
    let (entries, _) =
        relative(run(&[root.path().to_path_buf()], &rules(&[".venv"], &[])), root.path());
    assert_eq!(
        paths_of(&entries),
        ["<root>", "<root>\\app", "<root>\\app\\.VENV.txt", "<root>\\app\\main.py"]
    );
}

#[test]
fn excluded_paths_prune_only_the_matching_folder() {
    let root = tree(&["a/cache/x.bin", "b/cache/y.bin"]);
    let pattern = format!("{}\\a\\cache", root.path().display());
    let (entries, _) =
        relative(run(&[root.path().to_path_buf()], &rules(&[], &[pattern])), root.path());
    assert_eq!(
        paths_of(&entries),
        ["<root>", "<root>\\a", "<root>\\b", "<root>\\b\\cache", "<root>\\b\\cache\\y.bin"]
    );
}

#[test]
fn missing_and_file_roots_are_reported_while_others_are_scanned() {
    let root = tree(&["file.txt", "kept/"]);
    let missing = root.path().join("missing");
    let file = root.path().join("file.txt");
    let kept = root.path().join("kept");
    let report = run(&[missing.clone(), file.clone(), kept], &rules(&[], &[]));
    let (index, unreadable) = report.into_parts();
    assert_eq!(index.len(), 1);
    let mut expected = vec![missing.display().to_string(), file.display().to_string()];
    expected.sort();
    assert_eq!(unreadable, expected);
}

#[test]
fn unreadable_folders_are_reported_and_skipped() {
    let root = tree(&["open/a.txt", "locked/secret.txt"]);
    let locked = root.path().join("locked");
    let lock = Locked::new(&locked);
    let report = run(&[root.path().to_path_buf()], &rules(&[], &[]));
    drop(lock);
    let (entries, unreadable) = relative(report, root.path());
    assert_eq!(
        paths_of(&entries),
        ["<root>", "<root>\\locked", "<root>\\open", "<root>\\open\\a.txt"]
    );
    assert_eq!(unreadable, [locked.display().to_string()]);
}

#[test]
fn junctions_are_listed_as_folders_but_never_followed() {
    let root = tree(&["real/inner.txt"]);
    let link = root.path().join("loop");
    let status = hidden("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(root.path())
        .output()
        .expect("cmd runs");
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    let (entries, _) = relative(run(&[root.path().to_path_buf()], &rules(&[], &[])), root.path());
    assert_eq!(
        paths_of(&entries),
        ["<root>", "<root>\\loop", "<root>\\real", "<root>\\real\\inner.txt"]
    );
    assert!(entries[1].1.is_dir());
}

#[test]
fn progress_counts_entries_and_a_cancelled_scan_reports_it() {
    let root = tree(&["a/b/c.txt", "d.txt"]);
    let progress = Progress::default();
    let report = scan(&[root.path().to_path_buf()], &rules(&[], &[]), &progress, NAMES_BUDGET);
    drop(report.expect("scan succeeds"));
    assert_eq!(progress.entries(), 4);
    progress.cancel();
    let cancelled = scan(&[root.path().to_path_buf()], &rules(&[], &[]), &progress, NAMES_BUDGET);
    assert_eq!(cancelled.map(|_| ()), Err(ScanError::Cancelled));
}

#[test]
fn a_full_index_is_an_error_not_a_partial_result() {
    let root = tree(&["a-rather-long-file-name.txt"]);
    let outcome = scan(&[root.path().to_path_buf()], &rules(&[], &[]), &Progress::default(), 40);
    assert_eq!(outcome.map(|_| ()), Err(ScanError::Build(BuildError::Full)));
}

#[test]
fn errors_read_as_sentences() {
    assert_eq!(ScanError::Cancelled.to_string(), "the scan was cancelled");
    assert_eq!(ScanError::from(BuildError::Full).to_string(), BuildError::Full.to_string());
}

#[test]
fn root_names_drop_trailing_separators() {
    assert_eq!(root_name(Path::new("C:\\")), "C:");
    assert_eq!(root_name(Path::new("D:\\data\\")), "D:\\data");
    assert_eq!(root_name(Path::new("E:/x/")), "E:/x");
    assert_eq!(root_name(Path::new("\\")), "\\");
}

#[test]
fn times_convert_to_signed_unix_seconds() {
    let five = Duration::from_secs(5);
    assert_eq!(unix_seconds(UNIX_EPOCH + five), 5);
    assert_eq!(unix_seconds(UNIX_EPOCH - five), -5);
    assert_eq!(unix_seconds(UNIX_EPOCH), 0);
    let half = Duration::from_millis(500);
    assert_eq!(unix_seconds(UNIX_EPOCH - half), -1, "rounds down, as directory listings do");
    assert_eq!(unix_seconds(UNIX_EPOCH + half), 0);
}

#[test]
fn many_roots_and_deep_trees_are_complete() {
    let root = tree(&[]);
    let deep = (0..40_u32).map(|level| format!("d{level}/")).collect::<Vec<_>>().concat();
    write_tree(root.path(), &[&format!("{deep}leaf.txt")]);
    let wide: Vec<String> = (0..300_u32).map(|file| format!("wide/f{file}.txt")).collect();
    write_tree(root.path(), &wide.iter().map(String::as_str).collect::<Vec<_>>());
    let (entries, _) = relative(run(&[root.path().to_path_buf()], &rules(&[], &[])), root.path());
    assert_eq!(entries.len(), 1 + 40 + 1 + 1 + 300);
}

pub(super) fn own(folder: &Path) -> Meta {
    meta_of(&fs::symlink_metadata(folder).expect("the folder exists"))
}

pub(super) fn entry(entries: &[(String, Meta)], path: &str) -> Option<Meta> {
    entries.iter().find(|found| found.0 == path).map(|found| found.1)
}

#[test]
fn a_folder_carries_its_own_time_not_the_copy_in_its_parents_listing() {
    let dir = tree(&["data/X/old.txt"]);
    let root = dir.path().join("data");
    dated_then_changed(&root.join("X"));
    let (entries, _) = relative(run(slice::from_ref(&root), &rules(&[], &[])), &root);
    assert_eq!(entry(&entries, "<root>\\X"), Some(own(&root.join("X"))));
}

#[test]
fn names_ending_in_a_dot_and_paths_past_260_characters_are_scanned_as_they_are() {
    let dir = tree(&["data/plain/a.txt"]);
    let root = dir.path().join("data");
    let dotted = verbatim(&root.join("plain."));
    fs::create_dir_all(&dotted).expect("a folder named with a final dot");
    write_file(&dotted.join("b.txt"), b"b");
    write_file(&verbatim(&root.join("spaced ")), b"s");
    let deep =
        (0..40_u32).fold(root.join("deep"), |path, level| path.join(format!("level{level:02}")));
    write_file(&deep.join("far.txt"), b"x");
    let (entries, unreadable) = relative(run(slice::from_ref(&root), &rules(&[], &[])), &root);
    let paths: Vec<&str> = entries.iter().map(|found| found.0.as_str()).collect();
    assert!(
        paths.contains(&"<root>\\plain.\\b.txt") && paths.contains(&"<root>\\plain\\a.txt"),
        "{paths:?}"
    );
    assert!(!paths.contains(&"<root>\\plain.\\a.txt"), "not the contents of its sibling");
    assert!(paths.contains(&"<root>\\spaced "), "{paths:?}");
    assert!(paths.iter().any(|path| path.ends_with("level39\\far.txt")), "{paths:?}");
    assert_eq!(unreadable, Vec::<String>::new());
}

#[test]
fn a_folder_dated_into_the_future_then_changed_carries_its_current_date() {
    let dir = tree(&["data/X/old.txt"]);
    let root = dir.path().join("data");
    let folder = root.join("X");
    let future = UNIX_EPOCH.checked_add(Duration::from_secs(4_000_000_000)).expect("in 2096");
    set_times(&folder, future, future);
    drop(run(slice::from_ref(&root), &rules(&[], &[])));
    write_file(&folder.join("added.txt"), b"x");
    let (entries, _) = relative(run(slice::from_ref(&root), &rules(&[], &[])), &root);
    assert_eq!(entry(&entries, "<root>\\X"), Some(own(&folder)));
    assert!(own(&folder).modified() < 4_000_000_000, "the change moved the date back");
}

#[test]
fn files_and_folders_carry_the_time_they_were_made() {
    let dir = tree(&["data/X/a.txt"]);
    let root = dir.path().join("data");
    let made = UNIX_EPOCH.checked_add(Duration::from_secs(1_500_000_007)).expect("in 2017");
    let changed = UNIX_EPOCH.checked_add(Duration::from_secs(1_600_000_013)).expect("in 2020");
    set_times(&root.join("X").join("a.txt"), made, changed);
    set_times(&root.join("X"), made, changed);
    let (entries, _) = relative(run(slice::from_ref(&root), &rules(&[], &[])), &root);
    for path in ["<root>\\X", "<root>\\X\\a.txt"] {
        let meta = entry(&entries, path).expect("scanned");
        assert_eq!((meta.created(), meta.modified()), (1_500_000_007, 1_600_000_013), "{path}");
    }
}

#[test]
fn a_folder_that_is_gone_or_no_folder_is_not_reported_unreadable() {
    let dir = tree(&["data/a.txt"]);
    let unreadable = Mutex::new(Vec::new());
    for gone in [dir.path().join("missing"), dir.path().join("data").join("a.txt")] {
        assert!(readable(&unreadable, win32::list(&gone), &gone).is_none(), "{}", gone.display());
    }
    assert_eq!(*unreadable.lock().expect("not poisoned"), Vec::<String>::new());
}

#[test]
fn a_folder_without_its_own_entry_keeps_the_date_its_parent_lists() {
    let root = Root { key: 0, meta: Meta::dir(1), name: "R".to_owned() };
    let child = |name: &str, dir_key, meta| Child { dir_key, meta, name: name.to_owned() };
    let listings = vec![
        Listing {
            children: vec![child("sub", Some(1), Meta::dir(5)), child("f", None, Meta::file(3, 4))],
            key: 0,
            own: None,
        },
        Listing { children: Vec::new(), key: 1, own: None },
    ];
    let index = assemble(vec![root], listings, 2, NAMES_BUDGET).expect("assembles");
    let found: Vec<(String, Meta)> =
        index.ids().map(|id| (index.name(id).to_owned(), index.meta(id))).collect();
    let expected = [("R", Meta::dir(1)), ("sub", Meta::dir(5)), ("f", Meta::file(3, 4))];
    assert_eq!(found, expected.map(|(name, meta)| (name.to_owned(), meta)));
}

#[test]
fn a_listing_of_a_folder_that_no_listing_names_is_refused() {
    let orphan = Listing { children: Vec::new(), key: 7, own: None };
    let outcome = assemble(Vec::new(), vec![orphan], 8, NAMES_BUDGET);
    assert_eq!(outcome.err(), Some(ScanError::Build(BuildError::UnknownParent)));
}
