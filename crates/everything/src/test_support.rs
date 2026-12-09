use alloc::rc::Rc;
use core::cell::RefCell;
use core::fmt;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

use crate::app::controller::{Job, Spawner};
use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta, SEPARATOR};

#[derive(Debug)]
pub(crate) struct InlineSpawner;

impl Spawner for InlineSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        job();
        Ok(())
    }
}

#[derive(Clone, Default)]
pub(crate) struct HeldSpawner {
    jobs: Rc<RefCell<Vec<Job>>>,
}

impl HeldSpawner {
    pub(crate) fn run_all(&self) {
        let jobs: Vec<Job> = self.jobs.borrow_mut().drain(..).collect();
        for job in jobs {
            job();
        }
    }
}

impl fmt::Debug for HeldSpawner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HeldSpawner({} jobs)", self.jobs.borrow().len())
    }
}

impl Spawner for HeldSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        self.jobs.borrow_mut().push(job);
        Ok(())
    }
}

pub(crate) fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    let _: &mut Command = command.creation_flags(0x0800_0000);
    command
}

pub(crate) fn index_of(entries: &[(&str, Meta)]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let mut ids: HashMap<&str, EntryId> = HashMap::new();
    for &(path, meta) in entries {
        let (parent, name) = path.rsplit_once(SEPARATOR).map_or((None, path), |(folder, name)| {
            (Some(*ids.get(folder).expect("parents are listed before their children")), name)
        });
        let id = builder.push(parent, name, meta).expect("fixture fits the index");
        assert!(ids.insert(path, id).is_none(), "fixture paths are unique: {path}");
    }
    builder.finish()
}

pub(crate) fn random_tree(shape: &[(usize, String)]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let mut ids: Vec<EntryId> = Vec::new();
    for (choice, name) in shape {
        let parent = ids.get(*choice).copied();
        ids.push(builder.push(parent, name, Meta::dir(0)).expect("fits"));
    }
    builder.finish()
}

pub(crate) fn sorted_paths(index: &Index, ids: &[EntryId]) -> Vec<String> {
    let mut paths: Vec<String> = ids.iter().map(|&id| index.path(id)).collect();
    paths.sort();
    paths
}

pub(crate) fn tree(entries: &[&str]) -> TempDir {
    let root = tempfile::tempdir().expect("temporary folder");
    write_tree(root.path(), entries);
    root
}

pub(crate) fn write_tree(root: &Path, entries: &[&str]) {
    for entry in entries {
        let path = root.join(entry.trim_end_matches('/'));
        if entry.ends_with('/') {
            fs::create_dir_all(&path).expect("create folder");
        } else {
            fs::create_dir_all(path.parent().expect("files have a folder")).expect("create folder");
            let mut file = fs::File::create(&path).expect("create file");
            io::Write::write_all(&mut file, entry.as_bytes()).expect("write file");
        }
    }
}
