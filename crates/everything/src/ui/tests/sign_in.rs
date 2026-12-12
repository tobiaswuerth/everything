use std::path::Path;

use eframe::egui::ViewportCommand;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::starts::{first_frames, startup_commands};
use super::{
    EverythingApp, app_with, fixture, fixture_without_tray, inline, platform, prepare, settle,
    store,
};
use crate::domain::placement::Placement;
use crate::domain::settings::Theme;
use crate::system::autostart::Registered;
use crate::system::tray::TrayCommand;
use crate::test_support::{FakeAutostart, FakeClock, FakeSummons, FakeTray, RecordingDesktop};
use crate::ui::{Start, start};

const SIGN_IN: &str = "Start at sign-in, in the background";
const OTHER: &str = r#""D:\old\everything.exe" --background"#;

fn started(
    dir: &Path,
    start: Start,
    (tray, summons): (&FakeTray, &FakeSummons),
) -> Harness<'static, EverythingApp> {
    let clock = FakeClock::default();
    let mut shared = platform(RecordingDesktop::default(), Some(tray.clone()), &clock);
    shared.summons = Box::new(summons.clone());
    let app = app_with(dir, inline(dir, &clock), start, shared);
    Harness::builder().with_max_steps(0).build_eframe(move |_creation| app)
}

fn settings_with(
    autostart: &FakeAutostart,
) -> (tempfile::TempDir, Harness<'static, EverythingApp>) {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let clock = FakeClock::default();
    let mut shared = platform(RecordingDesktop::default(), None, &clock);
    shared.autostart = Box::new(autostart.clone());
    let app = app_with(dir.path(), inline(dir.path(), &clock), Start::Normal, shared);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    press(&mut harness, "Settings");
    (dir, harness)
}

fn press(harness: &mut Harness<'_, EverythingApp>, label: &str) {
    harness.get_by_label(label).click();
    settle(harness);
}

fn ticked(harness: &Harness<'_, EverythingApp>) -> bool {
    let node = harness.get_by_role_and_label(Role::CheckBox, SIGN_IN);
    node.accesskit_node().toggled() == Some(Toggled::True)
}

fn count(commands: &[ViewportCommand], wanted: &ViewportCommand) -> usize {
    commands.iter().filter(|&command| command == wanted).count()
}

#[test]
fn ticking_the_start_at_sign_in_and_saving_makes_windows_start_this_copy() {
    let autostart = FakeAutostart::default();
    let (_dir, mut harness) = settings_with(&autostart);
    assert!(!ticked(&harness));
    press(&mut harness, SIGN_IN);
    press(&mut harness, "Save");
    assert_eq!(autostart.now(), Registered::This);
    press(&mut harness, "Settings");
    assert!(ticked(&harness), "the box shows what Windows starts");
}

#[test]
fn unticking_it_and_saving_stops_the_start_at_sign_in() {
    let autostart = FakeAutostart::starting(Registered::This);
    let (_dir, mut harness) = settings_with(&autostart);
    assert!(ticked(&harness));
    press(&mut harness, SIGN_IN);
    press(&mut harness, "Save");
    assert_eq!(autostart.now(), Registered::Nothing);
}

#[test]
fn cancel_leaves_the_start_at_sign_in_as_it_was() {
    let autostart = FakeAutostart::default();
    let (_dir, mut harness) = settings_with(&autostart);
    press(&mut harness, SIGN_IN);
    press(&mut harness, "Cancel");
    assert_eq!(autostart.now(), Registered::Nothing);
}

#[test]
fn another_copy_started_at_sign_in_is_named_and_stays_until_ticked_here() {
    let autostart = FakeAutostart::starting(Registered::Other(OTHER.to_owned()));
    let (_dir, mut harness) = settings_with(&autostart);
    assert!(!ticked(&harness));
    let note = format!("Windows starts another copy: {OTHER}");
    assert!(harness.query_by_label(&note).is_some(), "it names the copy");
    press(&mut harness, "Save");
    assert_eq!(autostart.now(), Registered::Other(OTHER.to_owned()), "other changes leave it");
    press(&mut harness, "Settings");
    press(&mut harness, SIGN_IN);
    press(&mut harness, "Save");
    assert_eq!(autostart.now(), Registered::This);
}

#[test]
fn when_windows_cannot_tell_the_box_is_off_and_the_rest_still_saves() {
    let (dir, mut harness) = settings_with(&FakeAutostart::unreadable());
    let node = harness.get_by_role_and_label(Role::CheckBox, SIGN_IN);
    assert!(node.accesskit_node().is_disabled());
    let reason = "Cannot tell what Windows starts at sign-in: registry unavailable";
    assert!(harness.query_by_label(reason).is_some());
    press(&mut harness, "Dark");
    press(&mut harness, "Save");
    assert!(harness.query_by_label("Save").is_none(), "the dialog closed");
    assert_eq!(store(dir.path()).load().expect("loads").theme(), Theme::Dark);
}

#[test]
fn when_windows_refuses_the_change_the_dialog_stays_and_says_why() {
    let autostart = FakeAutostart::refusing();
    let (_dir, mut harness) = settings_with(&autostart);
    press(&mut harness, SIGN_IN);
    press(&mut harness, "Save");
    let error = "could not change what Windows starts at sign-in: access denied";
    assert!(harness.query_by_label(error).is_some());
    assert!(harness.query_by_label("Save").is_some(), "the dialog stays open");
    assert_eq!(autostart.now(), Registered::Nothing);
}

#[test]
fn a_background_start_hides_in_the_tray_once_drawn_and_its_icon_brings_it_back() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let tray = FakeTray::default();
    let mut harness = started(dir.path(), Start::Background, (&tray, &FakeSummons::default()));
    let commands = first_frames(&mut harness);
    assert_eq!(count(&commands, &ViewportCommand::Visible(false)), 1, "{commands:?}");
    assert_eq!(count(&commands, &ViewportCommand::Minimized(true)), 0, "{commands:?}");
    assert_eq!(tray.shown(), [true]);
    assert!(format!("{:?}", harness.state()).contains("window: Hidden"));
    tray.press(TrayCommand::Show);
    harness.step();
    assert!(super::tray::commands(&harness).contains(&ViewportCommand::Visible(true)));
    harness.run_steps(2);
    assert!(harness.query_by_label("6 objects").is_some(), "it indexed meanwhile");
}

#[test]
fn a_second_start_while_the_window_is_still_opening_shows_it_for_good() {
    for start in [Start::Background, Start::Minimized] {
        let dir = fixture();
        prepare(dir.path(), &[&dir.path().join("data")]);
        let summons = FakeSummons::default();
        summons.ask();
        let mut harness = started(dir.path(), start, (&FakeTray::default(), &summons));
        let commands = first_frames(&mut harness);
        let state = format!("{:?}", harness.state());
        assert!(state.contains("window: Shown"), "{start:?}: {commands:?}");
        assert_eq!(
            count(&commands, &ViewportCommand::Visible(false)),
            0,
            "{start:?}: {commands:?}"
        );
        assert_eq!(
            count(&commands, &ViewportCommand::Minimized(true)),
            0,
            "{start:?}: {commands:?}"
        );
    }
}

#[test]
fn a_background_start_without_a_tray_minimizes_once_drawn() {
    let commands = startup_commands(Start::Background);
    assert_eq!(count(&commands, &ViewportCommand::Minimized(true)), 1, "{commands:?}");
    assert_eq!(count(&commands, &ViewportCommand::Visible(false)), 0, "{commands:?}");
}

#[test]
fn with_the_tray_turned_off_a_background_start_minimizes() {
    let dir = fixture_without_tray();
    let tray = FakeTray::default();
    let mut harness = started(dir.path(), Start::Background, (&tray, &FakeSummons::default()));
    let commands = first_frames(&mut harness);
    assert_eq!(count(&commands, &ViewportCommand::Minimized(true)), 1, "{commands:?}");
    assert_eq!(count(&commands, &ViewportCommand::Visible(false)), 0, "{commands:?}");
    assert_eq!(tray.shown(), [false]);
}

#[test]
fn a_background_start_opens_without_focus_where_the_window_was_left() {
    let viewport = start::options(Start::Background, Placement::default()).viewport;
    assert_eq!(viewport.active, Some(false));
    assert_eq!(viewport.taskbar, None, "it keeps its taskbar button for when it is shown");
    assert_eq!(viewport.position, None);
}
