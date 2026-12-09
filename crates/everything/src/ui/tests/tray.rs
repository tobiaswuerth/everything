use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, app_with, fixture, inline, platform, prepare, settle, store, visible};
use crate::domain::settings::{Settings, SettingsDraft};
use crate::system::tray::TrayCommand;
use crate::test_support::{FakeTray, RecordingDesktop};
use crate::ui::Start;
use crate::ui::waker;

fn docked(dir: &Path, tray: &FakeTray, start: Start) -> Harness<'static, EverythingApp> {
    let shared = platform(RecordingDesktop::default(), Some(tray.clone()));
    let app = app_with(dir, inline(dir), start, shared);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    harness
}

fn commands(harness: &Harness<'_, EverythingApp>) -> Vec<ViewportCommand> {
    let output = harness.output().viewport_output.get(&ViewportId::ROOT);
    output.map_or_else(Vec::new, |root| root.commands.clone())
}

fn close(harness: &mut Harness<'_, EverythingApp>) -> Vec<ViewportCommand> {
    let events = &mut harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events;
    events.push(ViewportEvent::Close);
    harness.step();
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.clear();
    commands(harness)
}

fn hides(commands: &[ViewportCommand]) -> bool {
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
fn without_a_tray_closing_quits() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let app = app_with(
        dir.path(),
        inline(dir.path()),
        Start::Normal,
        platform(RecordingDesktop::default(), None),
    );
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    assert!(!hides(&close(&mut harness)));
}

#[test]
fn turning_the_tray_off_in_settings_is_saved_and_hides_the_icon() {
    let tray = FakeTray::default();
    let (dir, mut harness) = opened(&tray, Start::Normal);
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    harness.get_by_label("Keep running in the tray when the window is closed").click();
    settle(&mut harness);
    harness.get_by_label("Save").click();
    settle(&mut harness);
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
        "Dock { allowed: true, exiting: false, tray: true, visible: true, wanted: Some(true) }";
    assert!(format!("{:?}", harness.state()).contains(shown));
    tray.press(TrayCommand::Exit);
    harness.step();
    assert!(format!("{:?}", harness.state()).contains("exiting: true"));
}
