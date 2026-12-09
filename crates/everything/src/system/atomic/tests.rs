use core::time::Duration;
use std::fs::{self, File, FileTimes};
use std::io::Write as _;
use std::path::Path;
use std::process;
use std::time::SystemTime;

use super::replace;
use crate::test_support::{tree, write_file};

fn aged(path: &Path, minutes: u64) {
    let modified = SystemTime::now().checked_sub(Duration::from_mins(minutes)).expect("past time");
    let file = File::options().write(true).open(path).expect("exists");
    file.set_times(FileTimes::new().set_modified(modified)).expect("sets the time");
}

#[test]
fn leftovers_an_hour_old_are_removed_by_the_next_write_of_that_file() {
    let kept = [
        "index.bin.4000000001.tmp",
        "index.bin.4000000001..tmp",
        "index.bin.1.2.3.tmp",
        "index.bin.notes.tmp",
        "settings.toml.4000000001.0.tmp",
    ];
    let dir = tree(&kept);
    let pid = process::id();
    let running = [format!("index.bin.{pid}.99.tmp"), "index.bin.4000000001.7.tmp".to_owned()];
    let left = [format!("index.bin.{pid}.98.tmp"), "index.bin.4000000002.3.tmp".to_owned()];
    for name in running.iter().chain(&left) {
        write_file(&dir.path().join(name), b"partly written");
    }
    aged(&dir.path().join(&running[1]), 59);
    for name in kept.iter().copied().chain(left.iter().map(String::as_str)) {
        aged(&dir.path().join(name), 61);
    }
    replace(&dir.path().join("index.bin"), |writer| writer.write_all(b"index")).expect("writes");
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .expect("listable")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected: Vec<String> = kept.iter().map(|&name| name.to_owned()).collect();
    expected.extend(running);
    expected.push("index.bin".to_owned());
    expected.sort();
    assert_eq!(names, expected);
}
