use core::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};
use std::{env, io};

use super::{APPROVED, Autostart as _, NAME, RUN, Registered, RunKey, command};
use crate::system::win32::{Key, Raw, Values, app_hive, deleted_key, set_binary};

const COPY: &str = r"C:\Program Files\everything\everything.exe";
const OTHER: &str = r#""D:\old\everything.exe" --background"#;
const MARKED_OFF: [u8; 12] = [3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
// Windows' error for a key deleted while it is open.
const KEY_DELETED: i32 = 1018;

// Values that refuse every change below a subkey named, from the change of it with the number
// given on (0 for the first), and pass every other read and change on.
#[derive(Debug)]
struct Refusing {
    changed: RefCell<Vec<String>>,
    inner: Key,
    refused: Vec<(&'static str, usize)>,
}

impl Refusing {
    fn change(&self, subkey: &str) -> io::Result<()> {
        let mut changed = self.changed.borrow_mut();
        let earlier = changed.iter().filter(|seen| seen.as_str() == subkey).count();
        changed.push(subkey.to_owned());
        let refused = self.refused.iter().any(|&(key, from)| key == subkey && earlier >= from);
        if refused { Err(io::Error::other(format!("{subkey} refused"))) } else { Ok(()) }
    }
}

impl Values for Refusing {
    fn binary(&self, subkey: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.inner.binary(subkey, name)
    }

    fn delete(&self, subkey: &str, name: &str) -> io::Result<()> {
        self.change(subkey)?;
        self.inner.delete(subkey, name)
    }

    fn raw(&self, subkey: &str, name: &str) -> io::Result<Option<Raw>> {
        self.inner.raw(subkey, name)
    }

    fn set_raw(&self, subkey: &str, name: &str, raw: &Raw) -> io::Result<()> {
        self.change(subkey)?;
        self.inner.set_raw(subkey, name, raw)
    }

    fn set_string(&self, subkey: &str, name: &str, text: &str) -> io::Result<()> {
        self.change(subkey)?;
        self.inner.set_string(subkey, name, text)
    }

    fn string(&self, subkey: &str, name: &str) -> io::Result<Option<String>> {
        self.inner.string(subkey, name)
    }
}

fn hive(dir: &tempfile::TempDir) -> Key {
    app_hive(&dir.path().join("hive")).expect("a hive of its own")
}

fn this_copy(values: impl Values + 'static) -> RunKey {
    RunKey::new(Box::new(values), Ok(PathBuf::from(COPY)))
}

fn mine() -> String {
    command(Path::new(COPY)).expect("a Unicode path")
}

// A hive with the entry and mark given, behind values that refuse what is given.
fn refusing(
    dir: &tempfile::TempDir,
    (run, mark): (Option<&str>, Option<&[u8]>),
    refused: Vec<(&'static str, usize)>,
) -> RunKey {
    let inner = hive(dir);
    if let Some(command) = run {
        inner.set_string(RUN, NAME, command).expect("writes");
    }
    if let Some(bytes) = mark {
        set_binary(&inner, APPROVED, NAME, bytes).expect("marks");
    }
    this_copy(Refusing { changed: RefCell::default(), inner, refused })
}

// The entry and Task Manager's mark as they are now.
fn state(run: &RunKey) -> (Option<String>, Option<Vec<u8>>) {
    let entry = run.values.string(RUN, NAME).expect("reads");
    (entry, run.values.binary(APPROVED, NAME).expect("reads"))
}

#[test]
fn this_copy_starts_quoted_and_in_the_background() {
    assert_eq!(mine(), format!("\"{COPY}\" --background"));
}

#[test]
fn turning_it_on_makes_windows_start_this_copy_and_turning_it_off_stops_that() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = this_copy(hive(&dir));
    assert_eq!(run.registered().expect("reads"), Registered::Nothing);
    run.set(true).expect("writes");
    assert_eq!(state(&run), (Some(mine()), None));
    assert_eq!(run.registered().expect("reads"), Registered::This);
    run.set(false).expect("removes");
    assert_eq!(state(&run), (None, None));
    assert_eq!(run.registered().expect("reads"), Registered::Nothing);
    run.set(false).expect("removing nothing is fine");
}

#[test]
fn another_copy_is_named_and_turning_it_on_here_starts_this_one_instead() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = refusing(&dir, (Some(OTHER), None), Vec::new());
    assert_eq!(run.registered().expect("reads"), Registered::Other(OTHER.to_owned()));
    run.set(true).expect("writes");
    assert_eq!(run.registered().expect("reads"), Registered::This);
}

#[test]
fn this_copy_is_told_apart_from_others_as_windows_tells_names_apart() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = this_copy(hive(&dir));
    let kelvin = mine().replace('k', "\u{212a}");
    let cases =
        [(mine().to_uppercase(), Registered::This), (kelvin.clone(), Registered::Other(kelvin))];
    for (command, expected) in cases {
        run.values.set_string(RUN, NAME, &command).expect("writes");
        assert_eq!(run.registered().expect("reads"), expected, "{command}");
    }
}

#[test]
fn switched_off_in_task_manager_it_does_not_start_until_turned_on_here() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = refusing(&dir, (Some(&mine()), Some(&MARKED_OFF)), Vec::new());
    assert_eq!(run.registered().expect("reads"), Registered::Nothing);
    run.set(true).expect("writes");
    assert_eq!(state(&run), (Some(mine()), None), "the mark is gone");
    assert_eq!(run.registered().expect("reads"), Registered::This);
}

#[test]
fn switched_on_again_in_task_manager_it_starts() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let marked_on = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let run = refusing(&dir, (Some(&mine()), Some(&marked_on)), Vec::new());
    assert_eq!(run.registered().expect("reads"), Registered::This);
    for (first, expected) in [(7, Registered::Nothing), (6, Registered::This)] {
        let other = tempfile::tempdir().expect("temporary folder");
        let marked = refusing(&other, (Some(&mine()), Some(&[first, 0, 0, 0])), Vec::new());
        let found = marked.registered().expect("reads");
        assert_eq!(found, expected, "an odd first byte is off: {first}");
    }
    run.set(false).expect("removes");
    assert_eq!(state(&run), (None, None), "nothing is left behind");
}

#[test]
fn an_entry_that_names_nothing_or_is_not_text_starts_nothing_and_turning_it_on_replaces_it() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let key = hive(&dir);
    set_binary(&key, RUN, NAME, &[1, 0, 0, 0]).expect("writes");
    let run = this_copy(key);
    assert_eq!(run.registered().expect("reads"), Registered::Nothing, "not text");
    run.values.set_string(RUN, NAME, " ").expect("writes");
    assert_eq!(run.registered().expect("reads"), Registered::Nothing, "blank");
    run.set(true).expect("writes");
    assert_eq!(run.registered().expect("reads"), Registered::This);
}

#[test]
fn a_task_manager_mark_that_is_not_bytes_is_ignored() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let key = hive(&dir);
    key.set_string(RUN, NAME, &mine()).expect("writes");
    key.set_string(APPROVED, NAME, "switched off").expect("marks");
    assert_eq!(this_copy(key).registered().expect("reads"), Registered::This);
}

#[test]
fn a_copy_in_a_deep_folder_is_read_back_whole() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let deep = PathBuf::from(format!(r"C:\{}everything.exe", "a folder\\".repeat(40)));
    let run = RunKey::new(Box::new(hive(&dir)), Ok(deep.clone()));
    run.set(true).expect("writes");
    assert_eq!(state(&run).0, command(&deep).ok());
    assert_eq!(run.registered().expect("reads"), Registered::This);
}

#[test]
fn not_knowing_where_this_copy_is_nothing_is_read_or_written() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = RunKey::new(Box::new(hive(&dir)), Err(io::Error::other("gone")));
    let read = run.registered().expect_err("cannot compare");
    assert_eq!(read.to_string(), "cannot tell where this copy of the app is: gone");
    assert_eq!(run.set(true).expect_err("cannot write").to_string(), read.to_string());
    assert_eq!(state(&run), (None, None));
}

#[test]
fn a_path_that_is_not_valid_unicode_is_refused_rather_than_written_wrong() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let broken = PathBuf::from(OsString::from_wide(&[0x43, 0x3a, 0x5c, 0xd800, 0x2e, 0x65]));
    let run = RunKey::new(Box::new(hive(&dir)), Ok(broken));
    let refused = run.set(true).expect_err("refused");
    assert!(refused.to_string().contains("its path is not valid Unicode"), "{refused}");
    assert_eq!(state(&run), (None, None));
}

#[test]
fn a_registry_that_fails_says_so() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let root = hive(&dir);
    let run = this_copy(deleted_key(&root, r"Software\gone").expect("deletes"));
    for outcome in [run.registered().map(drop), run.set(true), run.set(false)] {
        assert_eq!(outcome.expect_err("refused").raw_os_error(), Some(KEY_DELETED));
    }
}

#[test]
fn an_entry_windows_refuses_to_change_leaves_the_mark_as_it_was() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = refusing(&dir, (Some(OTHER), Some(&MARKED_OFF)), vec![(RUN, 0)]);
    for on in [true, false] {
        drop(run.set(on).expect_err("refused"));
        assert_eq!(state(&run), (Some(OTHER.to_owned()), Some(MARKED_OFF.to_vec())), "{on}");
    }
}

#[test]
fn where_the_mark_cannot_go_the_entry_is_put_back_as_it_was() {
    for (before, on) in [(Some(OTHER), true), (None, true), (Some(OTHER), false)] {
        let dir = tempfile::tempdir().expect("temporary folder");
        let run = refusing(&dir, (before, Some(&MARKED_OFF)), vec![(APPROVED, 0)]);
        let refused = run.set(on).expect_err("refused");
        assert_eq!(refused.to_string(), format!("{APPROVED} refused"));
        let expected = (before.map(str::to_owned), Some(MARKED_OFF.to_vec()));
        assert_eq!(state(&run), expected, "{before:?} {on}");
    }
}

#[test]
fn an_entry_of_another_kind_is_put_back_exactly() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let inner = hive(&dir);
    set_binary(&inner, RUN, NAME, &[1, 2, 3]).expect("writes");
    let before = inner.raw(RUN, NAME).expect("reads");
    let refused = vec![(APPROVED, 0)];
    let run = this_copy(Refusing { changed: RefCell::default(), inner, refused });
    drop(run.set(true).expect_err("refused"));
    assert_eq!(run.values.raw(RUN, NAME).expect("reads"), before);
}

#[test]
fn where_the_entry_cannot_be_put_back_either_both_failures_are_named() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let run = refusing(&dir, (Some(OTHER), Some(&MARKED_OFF)), vec![(APPROVED, 0), (RUN, 1)]);
    let refused = run.set(true).expect_err("refused").to_string();
    let both = format!("{APPROVED} refused; putting the entry back failed too: {RUN} refused");
    assert_eq!(refused, both);
}

#[test]
fn the_app_names_its_own_file_for_the_current_user() {
    let run = RunKey::current_user();
    let exe = env::current_exe().expect("the test's own file");
    assert_eq!(run.command, command(&exe));
}
