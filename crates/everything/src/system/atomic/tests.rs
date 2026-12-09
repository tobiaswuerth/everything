use std::fs;
use std::io::Write as _;
use std::process;

use super::replace;
use crate::test_support::{tree, write_file};

#[test]
fn leftovers_of_writes_by_other_processes_are_removed_by_the_next_write_of_that_file() {
    let kept = [
        "index.bin.4000000001.tmp",
        "index.bin.4000000001..tmp",
        "index.bin.1.2.3.tmp",
        "index.bin.notes.tmp",
        "settings.toml.4000000001.0.tmp",
    ];
    let dir = tree(&kept);
    write_file(&dir.path().join("index.bin.4000000001.7.tmp"), b"left behind");
    let own = format!("index.bin.{}.99.tmp", process::id());
    write_file(&dir.path().join(&own), b"being written");
    replace(&dir.path().join("index.bin"), |writer| writer.write_all(b"index")).expect("writes");
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .expect("listable")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected: Vec<String> = kept.iter().map(|&name| name.to_owned()).collect();
    expected.extend(["index.bin".to_owned(), own]);
    expected.sort();
    assert_eq!(names, expected);
}
