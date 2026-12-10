use core::time::Duration;
use std::fs::{self, File, FileTimes};
use std::io::{self, Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::process;
use std::time::SystemTime;

use super::replace;
use crate::test_support::{Locked, tree, write_file};

const FAR: u64 = 1 << 62;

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
        "index.bin.pid.5.tmp",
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
    replace(dir.path(), "index.bin", |writer| writer.write_all(b"index")).expect("writes");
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

#[test]
fn a_write_that_fails_at_any_step_leaves_the_previous_file_and_no_temporary_file() {
    let dir = tree(&["data/index.bin"]);
    let folder = dir.path().join("data");
    let path = folder.join("index.bin");
    let missing = dir.path().join("missing");
    let attempt = replace(&missing, "index.bin", |writer| writer.write_all(b"new"));
    let created = attempt.expect_err("no folder");
    assert_eq!(created.kind(), io::ErrorKind::NotFound);
    let refused = replace(&folder, "index.bin", |_| Err(io::Error::other("refused")))
        .expect_err("write fails");
    assert_eq!(refused.to_string(), "refused");
    // The data stays in the buffer until the file is closed, where writing so far out fails.
    let flushed = replace(&folder, "index.bin", |writer| {
        let _position = writer.seek(SeekFrom::Start(FAR))?;
        writer.write_all(b"x")
    });
    assert!(flushed.is_err(), "a failing flush is reported");
    assert_eq!(fs::read(&path).expect("kept"), b"data/index.bin");
    assert_eq!(fs::read_dir(dir.path().join("data")).expect("listable").count(), 1);
}

#[test]
fn a_folder_that_cannot_be_listed_still_takes_the_write_and_keeps_its_leftovers() {
    let old = "index.bin.4000000002.3.tmp";
    let dir = tree(&[old]);
    aged(&dir.path().join(old), 61);
    let no_listing = Locked::new(dir.path());
    let written = replace(dir.path(), "index.bin", |writer| writer.write_all(b"index"));
    drop(no_listing);
    written.expect("writes without listing the folder");
    assert!(dir.path().join(old).is_file(), "nothing could be looked at, so nothing was removed");
    assert_eq!(fs::read(dir.path().join("index.bin")).expect("written"), b"index");
}
