use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::Cell;
use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::rows::menu;
use super::{
    EverythingApp, app_with, fixture, inline, measurer, platform, prepare, removals, settle, store,
    visible,
};
use crate::domain::settings::{Settings, SettingsDraft};
use crate::system::tray::{Shell, Tray, TrayCommand};
use crate::system::wake::Wake;
use crate::test_support::{FakeClock, FakeSummons, FakeTray, RecordingDesktop};
use crate::ui::start::{self, waker};
use crate::ui::{Platform, Start};

const NO_ICON: &str = "could not create the tray icon: no shell";

// A notification area that adds nothing: Windows remembers for good every program that ever added
// an icon, so no test adds one.
#[derive(Debug)]
struct Quiet;

// A tray whose icon cannot be shown while `failing` is set.
struct Flaky {
    failing: Rc<Cell<bool>>,
}

impl Tray for Flaky {
    fn next(&self) -> Option<TrayCommand> {
        None
    }

    fn set_visible(&self, _visible: bool) -> Result<(), String> {
        if self.failing.get() { Err(NO_ICON.to_owned()) } else { Ok(()) }
    }
}

fn docked(dir: &Path, tray: &FakeTray, start: Start) -> Harness<'static, EverythingApp> {
    let clock = FakeClock::default();
    let shared = platform(RecordingDesktop::default(), Some(tray.clone()), &clock);
    let app = app_with(dir, inline(dir, &clock), start, shared);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    harness
}

fn commands(harness: &Harness<'_, EverythingApp>) -> Vec<ViewportCommand> {
    let output = harness.output().viewport_output.get(&ViewportId::ROOT);
    output.map_or_else(Vec::new, |root| root.commands.clone())
}

pub(super) fn close(harness: &mut Harness<'_, EverythingApp>) -> Vec<ViewportCommand> {
    let events = &mut harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events;
    events.push(ViewportEvent::Close);
    harness.step();
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.clear();
    commands(harness)
}

pub(super) fn hides(commands: &[ViewportCommand]) -> bool {
    commands.contains(&ViewportCommand::CancelClose)
        && commands.contains(&ViewportCommand::Visible(false))
}

fn opened(tray: &FakeTray, start: Start) -> (tempfile::TempDir, Harness<'static, EverythingApp>) {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let harness = docked(dir.path(), tray, start);
    (dir, harness)
}

#[test]
fn closing_the_window_hides_it_to_the_tray_and_show_brings_it_back() {
    let tray = FakeTray::default();
    let (_dir, mut harness) = opened(&tray, Start::Normal);
    assert_eq!(tray.shown(), [true]);
    assert!(hides(&close(&mut harness)), "it keeps running");
    tray.press(TrayCommand::Show);
    harness.step();
    let shown = commands(&harness);
    for wanted in [ViewportCommand::Visible(true), ViewportCommand::Minimized(false)] {
        assert!(shown.contains(&wanted), "{shown:?}");
    }
    assert!(shown.contains(&ViewportCommand::Focus));
    settle(&mut harness);
    let copied = menu(&mut harness, "song.mp3", "Copy name");
    assert_eq!(copied, Some("song.mp3".to_owned()), "menus stay open once it is shown");
}

#[test]
fn exit_in_the_tray_quits_and_removes_the_icon() {
    let tray = FakeTray::default();
    let (_dir, mut harness) = opened(&tray, Start::Normal);
    tray.press(TrayCommand::Exit);
    harness.step();
    assert!(commands(&harness).contains(&ViewportCommand::Close));
    assert_eq!(tray.shown(), [true, false]);
    assert!(!hides(&close(&mut harness)), "the close goes through");
}

#[test]
fn with_the_tray_turned_off_closing_quits_and_no_icon_is_shown() {
    let dir = fixture();
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() = dir.path().join("data").display().to_string();
    *draft.close_to_tray_mut() = false;
    store(dir.path()).save(&Settings::default(), &draft.parse().expect("valid")).expect("saves");
    let tray = FakeTray::default();
    let mut harness = docked(dir.path(), &tray, Start::Normal);
    assert_eq!(tray.shown(), [false]);
    assert!(!hides(&close(&mut harness)));
}

#[test]
fn a_hidden_start_shows_no_icon_so_closing_quits() {
    let tray = FakeTray::default();
    let (_dir, mut harness) = opened(&tray, Start::Hidden);
    assert_eq!(tray.shown(), [false]);
    assert!(!hides(&close(&mut harness)));
}

#[test]
fn an_icon_that_cannot_be_shown_is_reported_and_closing_quits() {
    let tray = FakeTray::failing();
    let (_dir, mut harness) = opened(&tray, Start::Normal);
    assert!(visible(&harness, "6 objects | could not create the tray icon: no shell"));
    assert!(!hides(&close(&mut harness)), "never hidden without an icon to come back from");
    assert_eq!(tray.shown(), [true], "not retried every frame");
}

#[test]
fn a_tray_problem_stays_reported_after_the_columns_change() {
    let tray = FakeTray::failing();
    let (_dir, mut harness) = opened(&tray, Start::Normal);
    harness.get_by_role_and_label(Role::ColumnHeader, "Path").click_secondary();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::CheckBox, "Path").click();
    settle(&mut harness);
    assert!(visible(&harness, "6 objects | could not create the tray icon: no shell"));
}

#[test]
fn a_shell_problem_is_shown_beside_the_tray_problem() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let clock = FakeClock::default();
    let shared = platform(RecordingDesktop::failing(), Some(FakeTray::failing()), &clock);
    let app = app_with(dir.path(), inline(dir.path(), &clock), Start::Normal, shared);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    drop(menu(&mut harness, "song.mp3", "Open"));
    let both = format!("6 objects | could not start Explorer: no shell | {NO_ICON}");
    assert!(visible(&harness, &both));
}

#[test]
fn a_tray_problem_is_cleared_once_the_icon_could_be_changed() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let failing = Rc::new(Cell::new(true));
    let clock = FakeClock::default();
    let tray: Box<dyn Tray> = Box::new(Flaky { failing: Rc::clone(&failing) });
    let desktop = Box::new(RecordingDesktop::default());
    let summons = Box::new(FakeSummons::default());
    let shared = Platform {
        clock: Arc::new(clock.clone()),
        desktop,
        measurer: measurer(),
        removals: removals(),
        summons,
        tray: Some(tray),
    };
    let app = app_with(dir.path(), inline(dir.path(), &clock), Start::Normal, shared);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    assert!(visible(&harness, &format!("6 objects | {NO_ICON}")));
    failing.set(false);
    tray_turned_off(&mut harness);
    assert!(visible(&harness, "6 objects"), "the icon was removed without a problem");
}

fn tray_turned_off(harness: &mut Harness<'_, EverythingApp>) {
    harness.get_by_label("Settings").click();
    settle(harness);
    harness.get_by_label("Keep running in the tray when the window is closed").click();
    settle(harness);
    harness.get_by_label("Save").click();
    settle(harness);
}

#[test]
fn without_a_tray_closing_quits() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let clock = FakeClock::default();
    let app = app_with(
        dir.path(),
        inline(dir.path(), &clock),
        Start::Normal,
        platform(RecordingDesktop::default(), None, &clock),
    );
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    assert!(!hides(&close(&mut harness)));
}

#[test]
fn turning_the_tray_off_in_settings_is_saved_and_hides_the_icon() {
    let tray = FakeTray::default();
    let (dir, mut harness) = opened(&tray, Start::Normal);
    tray_turned_off(&mut harness);
    assert!(!store(dir.path()).load().expect("loads").close_to_tray());
    assert_eq!(tray.shown(), [true, false]);
}

#[test]
fn a_tray_click_wakes_the_window_up() {
    let mut idle = Harness::new_ui(|_ui| {});
    let _frames = idle.run();
    assert!(!idle.ctx.has_requested_repaint(), "nothing is pending");
    waker(idle.ctx.clone()).wake();
    assert!(idle.ctx.has_requested_repaint());
}

#[test]
fn the_app_reports_the_tray_state_for_diagnostics() {
    let tray = FakeTray::default();
    let (_dir, mut harness) = opened(&tray, Start::Normal);
    let shown =
        "Dock { allowed: true, tray: true, visible: true, wanted: Some(true), window: Shown }";
    assert!(format!("{:?}", harness.state()).contains(shown));
    assert!(hides(&close(&mut harness)));
    assert!(format!("{:?}", harness.state()).contains("window: Hidden"));
    tray.press(TrayCommand::Exit);
    harness.step();
    assert!(format!("{:?}", harness.state()).contains("window: Exiting"));
}

#[test]
fn a_second_start_brings_the_window_back_unless_it_was_started_hidden() {
    for (start, shows) in [(Start::Normal, true), (Start::Hidden, false)] {
        let dir = fixture();
        prepare(dir.path(), &[&dir.path().join("data")]);
        let clock = FakeClock::default();
        let summons = FakeSummons::default();
        let mut shared = platform(RecordingDesktop::default(), Some(FakeTray::default()), &clock);
        shared.summons = Box::new(summons.clone());
        let app = app_with(dir.path(), inline(dir.path(), &clock), start, shared);
        let mut harness = Harness::new_eframe(move |_creation| app);
        settle(&mut harness);
        if shows {
            assert!(hides(&close(&mut harness)), "in the tray");
        }
        summons.ask();
        harness.step();
        let commands = commands(&harness);
        assert_eq!(commands.contains(&ViewportCommand::Focus), shows, "{start:?}: {commands:?}");
        assert_eq!(commands.contains(&ViewportCommand::Visible(true)), shows, "{start:?}");
    }
}

#[test]
fn a_hidden_start_adds_no_tray_icon_and_the_others_add_one_or_say_why_not() {
    let wake = Wake::new(|| {});
    let quiet: Shell<Quiet, &str> = (|_builder| Ok(Quiet), |_icon, _shown| Ok(()));
    let (hidden, nothing) = start::tray(Start::Hidden, quiet, &wake);
    assert!(hidden.is_none() && nothing.is_none(), "no icon, and no problem with it");
    let (normal, fine) = start::tray(Start::Normal, quiet, &wake);
    assert!(normal.is_some() && fine.is_none());
    let refused: Shell<Quiet, &str> =
        (|_builder| Err("no notification area"), |_icon, _shown| Ok(()));
    let (minimized, problem) = start::tray(Start::Minimized, refused, &wake);
    assert!(minimized.is_none());
    assert_eq!(problem.as_deref(), Some("could not create the tray icon: no notification area"));
}
