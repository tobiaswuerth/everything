use std::env;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

use tempfile::TempDir;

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
