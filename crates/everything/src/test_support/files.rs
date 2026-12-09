use std::os::windows::process::CommandExt as _;
use std::path::Path;
use std::process::Command;
use std::{fs, io};

use tempfile::TempDir;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    let _: &mut Command = command.creation_flags(CREATE_NO_WINDOW);
    command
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
