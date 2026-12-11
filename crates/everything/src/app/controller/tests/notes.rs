use alloc::sync::Arc;

use super::{
    Controller, Mode, Switched, cache, indexer, names, notes, polled, settings, store_with, watched,
};
use crate::app::indexer::Indexer;
use crate::domain::index::NAMES_BUDGET;
use crate::domain::settings::{Settings, SettingsDraft, Theme};
use crate::system::scan::DiskScanner;
use crate::system::wake::Wake;
use crate::system::watch::NotifyWatcher;
use crate::test_support::{FakeClock, FakeWatcher, HeldSpawner, InlineSpawner, tree, write_file};

#[test]
fn a_stopped_scan_is_no_longer_reported_once_a_rescan_has_run() {
    let data = tree(&["files/a.txt"]);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let spawner = Switched::new(Mode::Drop);
    let mut controller =
        Controller::new(store, indexer(data.path(), spawner.clone(), NAMES_BUDGET));
    polled(&mut controller);
    assert_eq!(notes(&controller), ["the scan stopped unexpectedly; click Rescan to try again"]);
    spawner.switch(Mode::Hold);
    controller.rescan();
    spawner.held.run_all();
    polled(&mut controller);
    assert_eq!(notes(&controller), Vec::<&str>::new());
    assert!(names(&controller).contains(&"a.txt".to_owned()));
}

#[test]
fn every_root_that_cannot_be_watched_and_a_damaged_saved_index_are_reported_together() {
    let data = tree(&[]);
    let (first, second) = (data.path().join("gone-1"), data.path().join("gone-2"));
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = format!("{}\n{}", first.display(), second.display());
    let store = store_with(data.path(), &draft.parse().expect("valid"));
    write_file(&data.path().join("appdata").join("index.bin"), b"garbage");
    let held = HeldSpawner::default();
    let watcher = Box::new(NotifyWatcher::new(Wake::new(|| {})));
    let clock = Arc::new(FakeClock::default());
    let jobs = Box::new(held.clone());
    let indexer = Indexer::new(
        (cache(data.path()), Arc::new(DiskScanner)),
        jobs,
        watcher,
        clock,
        NAMES_BUDGET,
    );
    let mut controller = Controller::new(store, indexer);
    held.run(0);
    polled(&mut controller);
    let shown = notes(&controller).join(" | ");
    for root in [first, second] {
        let refused = format!("live updates are off for {}", root.display());
        assert!(shown.contains(&refused), "{shown}");
    }
    assert!(shown.contains("the saved index was not used"), "{shown}");
}

#[test]
fn saving_only_the_theme_keeps_the_problems_that_are_still_true() {
    let data = tree(&["files/a.txt"]);
    let problem = "live updates are off for files: access denied";
    let watcher = FakeWatcher::with_problem(problem);
    let store = store_with(data.path(), &settings(&data.path().join("files"), ""));
    let mut controller =
        Controller::new(store, watched(data.path(), InlineSpawner, &watcher, NAMES_BUDGET));
    polled(&mut controller);
    let mut draft = SettingsDraft::new(controller.settings());
    *draft.theme_mut() = Theme::Dark;
    controller.apply_settings(draft.parse().expect("valid")).expect("applies");
    assert_eq!(notes(&controller), [problem]);
}
