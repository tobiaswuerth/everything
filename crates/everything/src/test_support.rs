use alloc::collections::{BTreeSet, VecDeque};
use alloc::rc::Rc;
use core::cell::{Cell, RefCell};
use core::fmt;
use core::mem;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

use crate::app::jobs::{Job, Spawner};
use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta, SEPARATOR};
use crate::system::desktop::Desktop;
use crate::system::tray::{Tray, TrayCommand};
use crate::system::watch::{Changes, Feed, Watcher, Watching};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
    pub(crate) fn run(&self, position: usize) {
        let job = self.jobs.borrow_mut().remove(position);
        job();
    }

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

#[derive(Clone, Debug, Default)]
pub(crate) struct RecordingDesktop {
    calls: Rc<RefCell<Vec<String>>>,
    failing: bool,
}

impl RecordingDesktop {
    pub(crate) fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    pub(crate) fn failing() -> Self {
        Self { failing: true, ..Self::default() }
    }

    fn record(&self, kind: &str, path: &Path) -> io::Result<()> {
        self.calls.borrow_mut().push(format!("{kind} {}", path.display()));
        if self.failing { Err(io::Error::other("no shell")) } else { Ok(()) }
    }
}

impl Desktop for RecordingDesktop {
    fn open(&self, path: &Path) -> io::Result<()> {
        self.record("open", path)
    }

    fn reveal(&self, path: &Path) -> io::Result<()> {
        self.record("reveal", path)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FakeTray {
    commands: Rc<RefCell<VecDeque<TrayCommand>>>,
    failing: bool,
    shown: Rc<RefCell<Vec<bool>>>,
}

impl FakeTray {
    pub(crate) fn failing() -> Self {
        Self { failing: true, ..Self::default() }
    }

    pub(crate) fn press(&self, command: TrayCommand) {
        self.commands.borrow_mut().push_back(command);
    }

    pub(crate) fn shown(&self) -> Vec<bool> {
        self.shown.borrow().clone()
    }
}

impl Tray for FakeTray {
    fn next(&self) -> Option<TrayCommand> {
        self.commands.borrow_mut().pop_front()
    }

    fn set_visible(&self, visible: bool) -> Result<(), String> {
        self.shown.borrow_mut().push(visible);
        if self.failing {
            Err("could not create the tray icon: no shell".to_owned())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FakeFeed {
    folders: Rc<RefCell<BTreeSet<PathBuf>>>,
    overflowed: Rc<Cell<bool>>,
}

impl FakeFeed {
    pub(crate) fn changed(&self, folder: &Path) {
        let _new: bool = self.folders.borrow_mut().insert(folder.to_path_buf());
    }

    pub(crate) fn overflow(&self) {
        self.overflowed.set(true);
    }
}

impl Feed for FakeFeed {
    fn drain(&self) -> Changes {
        (mem::take(&mut *self.folders.borrow_mut()), self.overflowed.replace(false))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FakeWatcher {
    feed: FakeFeed,
    problems: Vec<String>,
    refused: Option<String>,
    watched: Rc<RefCell<Vec<Vec<PathBuf>>>>,
}

impl FakeWatcher {
    pub(crate) fn feed(&self) -> FakeFeed {
        self.feed.clone()
    }

    pub(crate) fn refusing(reason: &str) -> Self {
        Self { refused: Some(reason.to_owned()), ..Self::default() }
    }

    pub(crate) fn watched(&self) -> Vec<Vec<PathBuf>> {
        self.watched.borrow().clone()
    }

    pub(crate) fn with_problem(problem: &str) -> Self {
        Self { problems: vec![problem.to_owned()], ..Self::default() }
    }
}

impl Watcher for FakeWatcher {
    fn watch(&self, roots: &[PathBuf]) -> Result<Watching, String> {
        self.watched.borrow_mut().push(roots.to_vec());
        let watching = || Watching::new(Box::new(self.feed.clone()), self.problems.clone());
        self.refused.clone().map_or_else(|| Ok(watching()), Err)
    }
}
pub(crate) fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    let _: &mut Command = command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub(crate) fn flat_index<'name, I>(files: I) -> Index
where
    I: IntoIterator<Item = (&'name str, Meta)>,
{
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let root = builder.push(None, "R:", Meta::dir(0)).expect("root fits");
    for (name, meta) in files {
        let _id = builder.push(Some(root), name, meta).expect("fits");
    }
    builder.finish()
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
