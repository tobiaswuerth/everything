use core::time::Duration;
use std::env;
use std::fs::FileTimes;
use std::os::windows::fs::{FileTimesExt as _, OpenOptionsExt as _};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

use tempfile::TempDir;

// Opens folders as well as files.
const BACKUP_SEMANTICS: u32 = 0x0200_0000;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug)]
pub(crate) struct Locked {
    path: PathBuf,
    user: String,
}

impl Locked {
    pub(crate) fn denying(path: &Path, rights: &str) -> Self {
        let user = env::var("USERNAME").expect("Windows sets USERNAME");
        Self::icacls(path, &["/deny", &format!("{user}:{rights}")]);
        Self { path: path.to_path_buf(), user }
    }

    fn icacls(path: &Path, arguments: &[&str]) {
        let status = hidden("icacls").arg(path).args(arguments).output().expect("icacls runs");
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stdout));
    }

    pub(crate) fn new(path: &Path) -> Self {
        Self::denying(path, "(RD)")
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        Self::icacls(&self.path, &["/remove:d", &self.user]);
    }
}

pub(crate) fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    let _: &mut Command = command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub(crate) fn junction(link: &Path, target: &Path) {
    let made = hidden("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output();
    assert!(made.is_ok_and(|output| output.status.success()), "junction created");
}

pub(crate) fn set_times(path: &Path, created: SystemTime, modified: SystemTime) {
    let handle: fs::File = fs::OpenOptions::new()
        .write(true)
        .custom_flags(BACKUP_SEMANTICS)
        .open(path)
        .expect("a handle that may change times");
    let times = FileTimes::new().set_created(created).set_modified(modified);
    handle.set_times(times).expect("times set");
}

// Windows keeps a copy of a folder's dates in its parent's listing and refreshes it, lazily, when
// the folder is opened and closed. The folder is dated 2020-01-01 and opened once, so that the copy
// settles on that date; then a file is added: the folder has today, and the copy keeps 2020 until
// something opens the folder again.
pub(crate) fn dated_then_changed(folder: &Path) {
    let past = UNIX_EPOCH.checked_add(Duration::from_hours(438_288)).expect("the first of 2020");
    set_times(folder, past, past);
    let _settled = fs::read_dir(folder).expect("listable").count();
    write_file(&folder.join("added.txt"), b"x");
}

// The verbatim form reaches names that Win32 path handling would change, such as a final dot.
pub(crate) fn verbatim(path: &Path) -> PathBuf {
    PathBuf::from(format!(r"\\?\{}", path.display()))
}

pub(crate) fn short_path(path: &Path) -> PathBuf {
    let command = format!("/C for %I in (\"{}\") do @echo %~sI", path.display());
    let output = hidden("cmd").raw_arg(command).output().expect("cmd runs");
    PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
}

pub(crate) fn tree(entries: &[&str]) -> TempDir {
    let root = tempfile::tempdir().expect("temporary folder");
    write_tree(root.path(), entries);
    root
}

pub(crate) fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("files have a folder")).expect("create folder");
    let mut file = fs::File::create(path).expect("create file");
    io::Write::write_all(&mut file, bytes).expect("write file");
}

pub(crate) fn write_tree(root: &Path, entries: &[&str]) {
    for entry in entries {
        let path = root.join(entry.trim_end_matches('/'));
        if entry.ends_with('/') {
            fs::create_dir_all(&path).expect("create folder");
        } else {
            write_file(&path, entry.as_bytes());
        }
    }
}
