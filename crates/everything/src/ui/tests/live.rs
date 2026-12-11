use std::fs;
use std::path::Path;

use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Shape};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::rows::{chosen, menu};
use super::{
    EverythingApp, FRAME, app_with, elapse, fixture, indexer, platform, prepare, settle, visible,
};
use crate::app::jobs::Spawner;
use crate::test_support::{
    FakeClock, FakeWatcher, HeldSpawner, InlineSpawner, RecordingDesktop, write_file,
};
use crate::ui::Start;

const TWO_SECONDS: usize = 120;

struct Watched {
    clock: FakeClock,
    harness: Harness<'static, EverythingApp>,
    watcher: FakeWatcher,
}

impl Watched {
    // The circles the last frame drew: the Live dot alone, filled.
    fn circles(&self) -> Vec<(f32, bool)> {
        self.harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let Shape::Circle(circle) = &clipped.shape {
                    Some((circle.radius, circle.stroke.is_empty()))
                } else {
                    None
                }
            })
            .collect()
    }

    fn created(&self, dir: &Path, relative: &str) {
        let path = dir.join("data").join(relative);
        write_file(&path, b"");
        self.watcher.feed().changed(path.parent().expect("in a folder"));
    }

    fn new(dir: &Path) -> Self {
        Self::with(dir, Box::new(InlineSpawner), &RecordingDesktop::default())
    }

    fn two_seconds(&mut self) {
        elapse(&mut self.harness, &self.clock, TWO_SECONDS, FRAME);
    }

    fn with(dir: &Path, spawner: Box<dyn Spawner>, desktop: &RecordingDesktop) -> Self {
        prepare(dir, &[&dir.join("data")]);
        let (clock, watcher) = (FakeClock::default(), FakeWatcher::default());
        let indexer = indexer(dir, spawner, &watcher, &clock);
        let shown = platform(desktop.clone(), None, &clock);
        let app = app_with(dir, indexer, Start::Normal, shown);
        let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
        settle(&mut harness);
        Self { clock, harness, watcher }
    }
}

#[test]
fn a_live_change_leaves_the_live_dot_as_it_is() {
    let dir = fixture();
    let mut watched = Watched::new(dir.path());
    watched.two_seconds();
    let before = watched.circles();
    watched.created(dir.path(), "docs\\fresh.txt");
    for _frame in 0..TWO_SECONDS {
        elapse(&mut watched.harness, &watched.clock, 1, FRAME);
        assert_eq!(watched.circles(), before, "the dot alone, no ring");
    }
    assert!(watched.harness.query_by_label("fresh.txt").is_some(), "the change arrived");
}

#[test]
fn a_file_created_on_disk_is_listed_moments_later() {
    let dir = fixture();
    let mut watched = Watched::new(dir.path());
    watched.created(dir.path(), "docs\\fresh.txt");
    watched.two_seconds();
    assert!(visible(&watched.harness, "fresh.txt"));
    assert!(visible(&watched.harness, "7 objects"));
}

#[test]
fn the_list_holds_still_while_a_row_menu_is_open() {
    let dir = fixture();
    let mut watched = Watched::new(dir.path());
    watched.harness.get_by_label("song.mp3").click_secondary();
    settle(&mut watched.harness);
    watched.created(dir.path(), "docs\\a-first.txt");
    watched.two_seconds();
    assert!(!visible(&watched.harness, "a-first.txt"), "not while the menu is open");
    assert_eq!(chosen(&mut watched.harness, "Copy name"), Some("song.mp3".to_owned()));
    watched.two_seconds();
    assert!(visible(&watched.harness, "a-first.txt"), "applied once it closed");
}

// The press and the release each in a frame of their own, with one in between that holds the
// button down.
fn click_at(harness: &mut Harness<'_, EverythingApp>, at: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.input_mut().events.extend([Event::PointerMoved(at), button(true)]);
    harness.step();
    harness.step();
    harness.input_mut().events.push(button(false));
    harness.step();
}

fn selected(harness: &mut Harness<'_, EverythingApp>) -> Vec<String> {
    let (snapshot, rows, selection) = harness.state_mut().controller.results_mut().view();
    selection.ordered(rows).into_iter().map(|id| snapshot.name(id).to_owned()).collect()
}

#[test]
fn clicks_act_on_the_rows_shown_while_the_list_changes_under_them() {
    let dir = fixture();
    let (spawner, desktop) = (HeldSpawner::default(), RecordingDesktop::default());
    let mut watched = Watched::with(dir.path(), Box::new(spawner.clone()), &desktop);
    spawner.run_all();
    settle(&mut watched.harness);
    watched.created(dir.path(), "docs\\a-first.txt");
    watched.two_seconds();
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)", "the update is under way");
    let spot = watched.harness.get_by_label("song.mp3").rect().center();
    spawner.run_all();
    click_at(&mut watched.harness, spot);
    assert_eq!(selected(&mut watched.harness), ["song.mp3"], "a click in the update's frame");
    watched.harness.step();
    assert!(visible(&watched.harness, "a-first.txt"), "the update is shown after the click");
    click_at(&mut watched.harness, spot);
    settle(&mut watched.harness);
    assert_eq!(desktop.calls(), Vec::<String>::new(), "no file the first click did not pick");
    assert_eq!(selected(&mut watched.harness), ["Report.txt"], "a click on the row now there");
}

#[test]
fn the_selection_stays_on_its_files_when_the_list_changes() {
    let dir = fixture();
    let mut watched = Watched::new(dir.path());
    watched.harness.get_by_label("song.mp3").click();
    settle(&mut watched.harness);
    watched.created(dir.path(), "docs\\a-first.txt");
    watched.two_seconds();
    assert!(visible(&watched.harness, "a-first.txt"));
    watched.harness.get_by_label("Report.txt").click_modifiers(Modifiers::COMMAND);
    settle(&mut watched.harness);
    assert_eq!(
        menu(&mut watched.harness, "song.mp3", "Copy name"),
        Some("Report.txt\r\nsong.mp3".to_owned())
    );
}

#[test]
fn the_selection_stays_when_its_own_folder_changes() {
    let dir = fixture();
    let mut watched = Watched::new(dir.path());
    watched.harness.get_by_label("song.mp3").click();
    settle(&mut watched.harness);
    watched.created(dir.path(), "music\\beside.txt");
    watched.two_seconds();
    assert!(visible(&watched.harness, "beside.txt"));
    assert_eq!(selected(&mut watched.harness), ["song.mp3"], "after a file beside it came");
    watched.created(dir.path(), "music\\song.mp3");
    watched.two_seconds();
    assert_eq!(selected(&mut watched.harness), ["song.mp3"], "after it was written");
}

#[test]
fn the_selection_stays_on_its_files_after_a_full_scan() {
    let dir = fixture();
    let mut watched = Watched::new(dir.path());
    watched.harness.get_by_label("song.mp3").click();
    settle(&mut watched.harness);
    watched.harness.get_by_label("Report.txt").click_modifiers(Modifiers::COMMAND);
    settle(&mut watched.harness);
    watched.harness.get_by_label("Live").click();
    settle(&mut watched.harness);
    watched.harness.get_by_label("Rescan now").click();
    watched.two_seconds();
    assert_eq!(selected(&mut watched.harness), ["Report.txt", "song.mp3"]);
    fs::remove_file(dir.path().join("data").join("docs").join("Report.txt")).expect("deleted");
    watched.harness.get_by_label("Live").click();
    settle(&mut watched.harness);
    watched.harness.get_by_label("Rescan now").click();
    watched.two_seconds();
    assert_eq!(selected(&mut watched.harness), ["song.mp3"], "the deleted file drops out");
}
