use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::{Cell, RefCell};
use core::sync::atomic::{AtomicBool, Ordering};
use core::{fmt, mem};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::app::jobs::{Job, Spawner};
use crate::domain::changes::Changes;
use crate::domain::filter::ExcludeRules;
use crate::domain::index::Index;
use crate::system::autostart::{Autostart, Registered};
use crate::system::desktop::Desktop;
use crate::system::instance::Summons;
use crate::system::remove::{Removal, Remover};
use crate::system::scan::{Progress, ScanError, ScanReport, Scanner};
use crate::system::tray::{Tray, TrayCommand};
use crate::system::watch::{Feed, Watcher, Watching};

#[derive(Debug)]
pub(crate) struct InlineSpawner;

impl Spawner for InlineSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        job();
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct FailingSpawner;

impl Spawner for FailingSpawner {
    fn spawn(&self, job: Job) -> io::Result<()> {
        drop(job);
        Err(io::Error::other("no threads left"))
    }
}

// Finds the same made-up tree wherever it is asked to look: a scan of folders that exist only in a
// test.
#[derive(Debug)]
pub(crate) struct FixedScanner(Index);

impl FixedScanner {
    pub(crate) const fn new(index: Index) -> Self {
        Self(index)
    }
}

impl Scanner for FixedScanner {
    fn scan(
        &self,
        _roots: &[PathBuf],
        _rules: &ExcludeRules,
        _progress: &Progress,
        _limit: u32,
    ) -> Result<ScanReport, ScanError> {
        Ok(ScanReport::new(self.0.clone(), Vec::new()))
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

// Asks for the window as a second start would.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeSummons(Rc<Cell<bool>>);

impl FakeSummons {
    pub(crate) fn ask(&self) {
        self.0.set(true);
    }
}

impl Summons for FakeSummons {
    fn asked(&self) -> bool {
        self.0.replace(false)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FakeFeed(Rc<RefCell<Changes>>);

impl FakeFeed {
    pub(crate) fn changed(&self, folder: &Path) {
        self.0.borrow_mut().merge(Changes::listing(folder.to_path_buf()));
    }

    pub(crate) fn overflow(&self) {
        self.0.borrow_mut().merge(Changes::lost());
    }
}

impl Feed for FakeFeed {
    fn drain(&self) -> Changes {
        mem::take(&mut *self.0.borrow_mut())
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

// Records what it was asked to delete and deletes nothing.
#[derive(Clone, Debug, Default)]
pub(crate) struct RecordingRemover {
    calls: Arc<Mutex<Vec<String>>>,
    failing: Arc<AtomicBool>,
}

impl RecordingRemover {
    pub(crate) fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("no test panicked holding it").clone()
    }

    pub(crate) fn failing() -> Self {
        Self { failing: Arc::new(AtomicBool::new(true)), ..Self::default() }
    }

    pub(crate) fn heal(&self) {
        self.failing.store(false, Ordering::Relaxed);
    }
}

impl Remover for RecordingRemover {
    fn remove(&self, paths: &[PathBuf], how: Removal) -> io::Result<()> {
        let asked = paths.iter().map(|path| format!("{how:?} {}", path.display()));
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).extend(asked);
        if self.failing.load(Ordering::Relaxed) {
            Err(io::Error::other("1 of 2 items were not deleted"))
        } else {
            Ok(())
        }
    }
}

// What Windows starts at sign-in, as a value of its own; `unreadable` fails every read, `refusing`
// every change.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeAutostart {
    refusing: bool,
    registered: Rc<RefCell<Registered>>,
    unreadable: bool,
}

impl FakeAutostart {
    pub(crate) fn now(&self) -> Registered {
        self.registered.borrow().clone()
    }

    pub(crate) fn refusing() -> Self {
        Self { refusing: true, ..Self::default() }
    }

    pub(crate) fn starting(registered: Registered) -> Self {
        Self { registered: Rc::new(RefCell::new(registered)), ..Self::default() }
    }

    pub(crate) fn unreadable() -> Self {
        Self { unreadable: true, ..Self::default() }
    }
}

impl Autostart for FakeAutostart {
    fn registered(&self) -> io::Result<Registered> {
        if self.unreadable { Err(io::Error::other("registry unavailable")) } else { Ok(self.now()) }
    }

    fn set(&self, on: bool) -> io::Result<()> {
        if self.refusing {
            return Err(io::Error::other("access denied"));
        }
        *self.registered.borrow_mut() = if on { Registered::This } else { Registered::Nothing };
        Ok(())
    }
}
