use core::time::Duration;
use std::env;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{Progress, ScanError, ScanReport, root_name, scan, unix_seconds};
use crate::domain::filter::ExcludeRules;
use crate::domain::index::{BuildError, MAX_NAME_BYTES, Meta};
use crate::test_support::{hidden, tree, write_tree};

struct Locked {
    path: PathBuf,
    user: String,
}

impl Locked {
    fn icacls(path: &Path, arguments: &[&str]) {
        let status = hidden("icacls").arg(path).args(arguments).output().expect("icacls runs");
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stdout));
    }

    fn new(path: &Path) -> Self {
        let user = env::var("USERNAME").expect("Windows sets USERNAME");
        Self::icacls(path, &["/deny", &format!("{user}:(RD)")]);
        Self { path: path.to_path_buf(), user }
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        Self::icacls(&self.path, &["/remove:d", &self.user]);
    }
}

pub(super) fn rules(names: &[&str], paths: &[String]) -> ExcludeRules {
    let owned: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    ExcludeRules::new(&owned, paths).expect("valid rules")
}

pub(super) fn run(roots: &[PathBuf], rules: &ExcludeRules) -> ScanReport {
    scan(roots, rules, &Progress::default(), MAX_NAME_BYTES).expect("scan succeeds")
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
    let report = scan(&[root.path().to_path_buf()], &rules(&[], &[]), &progress, MAX_NAME_BYTES);
    drop(report.expect("scan succeeds"));
    assert_eq!(progress.entries(), 4);
    progress.cancel();
    let cancelled = scan(&[root.path().to_path_buf()], &rules(&[], &[]), &progress, MAX_NAME_BYTES);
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
