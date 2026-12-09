use core::time::Duration;
use std::path::Path;

use eframe::egui::{Event, Modifiers, PointerButton, ViewportId};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::tray::{close, hides};
use super::{EverythingApp, FRAME, app_with, fixture, indexer, platform, prepare, settle};
use crate::test_support::{
    FakeClock, FakeTray, FakeWatcher, InlineSpawner, RecordingDesktop, write_file,
};
use crate::ui::Start;

const HALF_SECOND: Duration = Duration::from_millis(500);

struct Unseen {
    clock: FakeClock,
    harness: Harness<'static, EverythingApp>,
    watcher: FakeWatcher,
}

impl Unseen {
    fn created(&self, dir: &Path, relative: &str) {
        let path = dir.join("data").join(relative);
        write_file(&path, b"");
        self.watcher.feed().changed(path.parent().expect("in a folder"));
    }

    fn listed(&self, name: &str) -> bool {
        let results = self.harness.state().controller.results();
        results.rows().iter().any(|&id| results.snapshot().name(id) == name)
    }

    // Runs the app as eframe does for a minimized or hidden window: its logic only, without a
    // frame, so egui's own input time stands still.
    fn logic_only(&mut self, seconds: u32, minimized: bool) {
        let mut input = self.harness.input().clone();
        input.viewports.entry(ViewportId::ROOT).or_default().minimized = Some(minimized);
        let ctx = self.harness.ctx.clone();
        for _tick in 0..seconds.saturating_mul(2) {
            self.clock.advance(HALF_SECOND);
            let mut frame = eframe::Frame::_new_kittest();
            let app = self.harness.state_mut();
            let _output = ctx.run_logic(&input, |logic| eframe::App::logic(app, logic, &mut frame));
        }
    }

    fn new(dir: &Path, start: Start, tray: Option<FakeTray>) -> Self {
        prepare(dir, &[&dir.join("data")]);
        let (clock, watcher) = (FakeClock::default(), FakeWatcher::default());
        let indexer = indexer(dir, Box::new(InlineSpawner), &watcher, &clock);
        let shown = platform(RecordingDesktop::default(), tray, &clock);
        let app = app_with(dir, indexer, start, shown);
        let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
        settle(&mut harness);
        Self { clock, harness, watcher }
    }

    // Presses the primary button on a row and keeps it down.
    fn pressed(&mut self, row: &str) {
        let spot = self.harness.get_by_label(row).rect().center();
        let press = Event::PointerButton {
            pos: spot,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        self.harness.input_mut().events.extend([Event::PointerMoved(spot), press]);
        self.harness.step();
    }
}

#[test]
fn a_minimized_window_keeps_its_list_current() {
    let dir = fixture();
    let mut unseen = Unseen::new(dir.path(), Start::Minimized, None);
    unseen.created(dir.path(), "docs\\fresh.txt");
    unseen.logic_only(3, true);
    assert!(unseen.listed("fresh.txt"), "listed while the window stays minimized");
}

#[test]
fn hiding_to_the_tray_closes_an_open_menu_so_the_list_stays_current() {
    let dir = fixture();
    let mut unseen = Unseen::new(dir.path(), Start::Normal, Some(FakeTray::default()));
    unseen.harness.get_by_label("song.mp3").click_secondary();
    settle(&mut unseen.harness);
    assert!(unseen.harness.query_by_label("Copy name").is_some(), "the menu is open");
    assert!(hides(&close(&mut unseen.harness)));
    unseen.created(dir.path(), "docs\\a-first.txt");
    unseen.logic_only(3, false);
    assert!(unseen.listed("a-first.txt"), "listed while the window is hidden");
    settle(&mut unseen.harness);
    assert!(unseen.harness.query_by_label("Copy name").is_none(), "the menu is gone");
}

#[test]
fn minimizing_closes_an_open_menu_so_the_list_stays_current() {
    let dir = fixture();
    let mut unseen = Unseen::new(dir.path(), Start::Normal, None);
    unseen.harness.get_by_label("song.mp3").click_secondary();
    settle(&mut unseen.harness);
    unseen.created(dir.path(), "docs\\a-first.txt");
    unseen.logic_only(3, true);
    assert!(unseen.listed("a-first.txt"), "listed while the window is minimized");
    settle(&mut unseen.harness);
    assert!(unseen.harness.query_by_label("Copy name").is_none(), "restored without the menu");
}

#[test]
fn a_button_still_down_when_the_window_was_minimized_holds_nothing() {
    let dir = fixture();
    let mut unseen = Unseen::new(dir.path(), Start::Normal, None);
    unseen.pressed("song.mp3");
    unseen.created(dir.path(), "docs\\a-first.txt");
    unseen.logic_only(3, true);
    assert!(unseen.listed("a-first.txt"), "listed while the window is minimized");
}

#[test]
fn a_button_still_down_when_the_window_was_hidden_holds_nothing() {
    let dir = fixture();
    let mut unseen = Unseen::new(dir.path(), Start::Normal, Some(FakeTray::default()));
    unseen.pressed("song.mp3");
    assert!(hides(&close(&mut unseen.harness)));
    unseen.created(dir.path(), "docs\\a-first.txt");
    unseen.logic_only(3, false);
    assert!(unseen.listed("a-first.txt"), "listed while the window is hidden");
}
