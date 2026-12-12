use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::Cell;
use std::io;
use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Modifiers, OutputCommand};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{
    EverythingApp, FRAME, app_with, fixture, inline, measurer, platform, prepare, removals, settle,
    visible,
};
use crate::domain::search;
use crate::system::desktop::Desktop;
use crate::test_support::{FakeAutostart, FakeClock, FakeSummons, RecordingDesktop, write_file};
use crate::ui::{Platform, Start};

const HUMAN_PAUSE_FRAMES: usize = 30;

// A shell that fails while `failing` is set.
#[derive(Debug)]
struct Flaky {
    failing: Rc<Cell<bool>>,
}

impl Flaky {
    fn started(&self) -> io::Result<()> {
        if self.failing.get() { Err(io::Error::other("no shell")) } else { Ok(()) }
    }
}

impl Desktop for Flaky {
    fn open(&self, _path: &Path) -> io::Result<()> {
        self.started()
    }

    fn reveal(&self, _path: &Path) -> io::Result<()> {
        self.started()
    }
}

fn open_recording(dir: &Path, desktop: &RecordingDesktop) -> Harness<'static, EverythingApp> {
    prepare(dir, &[&dir.join("data")]);
    let clock = FakeClock::default();
    let shown = platform(desktop.clone(), None, &clock);
    let app = app_with(dir, inline(dir, &clock), Start::Normal, shown);
    let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
    settle(&mut harness);
    harness
}

pub(super) fn menu(
    harness: &mut Harness<'_, EverythingApp>,
    row: &str,
    item: &str,
) -> Option<String> {
    harness.get_by_label(row).click_secondary();
    settle(harness);
    chosen(harness, item)
}

pub(super) fn chosen(harness: &mut Harness<'_, EverythingApp>, item: &str) -> Option<String> {
    harness.get_by_role_and_label(Role::Button, item).click();
    harness.step();
    let copied = harness.output().platform_output.commands.iter().find_map(|command| {
        if let OutputCommand::CopyText(text) = command { Some(text.clone()) } else { None }
    });
    settle(harness);
    copied
}

fn data(dir: &Path, relative: &str) -> String {
    dir.join("data").join(relative).display().to_string()
}

#[test]
fn the_row_menu_copies_the_full_path_of_the_row_clicked() {
    let dir = fixture();
    let mut harness = open_recording(dir.path(), &RecordingDesktop::default());
    let copied = menu(&mut harness, "song.mp3", "Copy full path");
    assert_eq!(copied, Some(data(dir.path(), "music\\song.mp3")));
    assert_eq!(menu(&mut harness, "Report.txt", "Copy name"), Some("Report.txt".to_owned()));
}

#[test]
fn a_full_path_with_a_space_is_copied_in_quotes() {
    let dir = fixture();
    write_file(&dir.path().join("data").join("music").join("two words.mp3"), b"");
    let mut harness = open_recording(dir.path(), &RecordingDesktop::default());
    let copied = menu(&mut harness, "two words.mp3", "Copy full path");
    assert_eq!(copied, Some(format!("\"{}\"", data(dir.path(), "music\\two words.mp3"))));
}

#[test]
fn control_and_shift_clicks_select_several_rows_which_are_copied_in_order() {
    let dir = fixture();
    let mut harness = open_recording(dir.path(), &RecordingDesktop::default());
    harness.get_by_label("song.mp3").click();
    settle(&mut harness);
    harness.get_by_label("Report.txt").click_modifiers(Modifiers::COMMAND);
    settle(&mut harness);
    let names = menu(&mut harness, "song.mp3", "Copy name");
    assert_eq!(names, Some("Report.txt\r\nsong.mp3".to_owned()));
    harness.get_by_label("music").click_modifiers(Modifiers::SHIFT);
    settle(&mut harness);
    let range = menu(&mut harness, "music", "Copy name");
    assert_eq!(range, Some("music\r\nreport-old.txt\r\nReport.txt".to_owned()));
}

#[test]
fn open_and_open_in_explorer_hand_the_full_path_to_the_shell() {
    let dir = fixture();
    let desktop = RecordingDesktop::default();
    let mut harness = open_recording(dir.path(), &desktop);
    drop(menu(&mut harness, "song.mp3", "Open in Explorer"));
    drop(menu(&mut harness, "Report.txt", "Open"));
    harness.run_steps(HUMAN_PAUSE_FRAMES);
    harness.get_by_label("report-old.txt").click();
    harness.step();
    harness.get_by_label("report-old.txt").click();
    settle(&mut harness);
    assert_eq!(
        desktop.calls(),
        [
            format!("reveal {}", data(dir.path(), "music\\song.mp3")),
            format!("open {}", data(dir.path(), "docs\\Report.txt")),
            format!("open {}", data(dir.path(), "docs\\report-old.txt")),
        ]
    );
}

#[test]
fn two_clicks_with_a_pause_between_them_open_nothing() {
    let dir = fixture();
    let desktop = RecordingDesktop::default();
    let mut harness = open_recording(dir.path(), &desktop);
    harness.get_by_label("song.mp3").click();
    settle(&mut harness);
    harness.run_steps(HUMAN_PAUSE_FRAMES);
    harness.get_by_label("song.mp3").click();
    settle(&mut harness);
    assert_eq!(desktop.calls(), Vec::<String>::new());
}

#[test]
fn a_shell_that_cannot_start_is_reported_until_it_starts_again() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let failing = Rc::new(Cell::new(true));
    let clock = FakeClock::default();
    let desktop = Box::new(Flaky { failing: Rc::clone(&failing) });
    let summons = Box::new(FakeSummons::default());
    let shown = Platform {
        autostart: Box::new(FakeAutostart::default()),
        clock: Arc::new(clock.clone()),
        desktop,
        measurer: measurer(),
        removals: removals(),
        summons,
        tray: None,
    };
    let app = app_with(dir.path(), inline(dir.path(), &clock), Start::Normal, shown);
    let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
    settle(&mut harness);
    drop(menu(&mut harness, "song.mp3", "Open"));
    let problem = "could not start Explorer: no shell";
    assert!(harness.query_by_label_contains(problem).is_some());
    drop(menu(&mut harness, "song.mp3", "Copy name"));
    assert!(harness.query_by_label_contains(problem).is_some(), "a copy says nothing of it");
    failing.set(false);
    drop(menu(&mut harness, "song.mp3", "Open in Explorer"));
    assert!(harness.query_by_label_contains(problem).is_none());
}

#[test]
fn filter_in_a_rows_menu_lists_only_what_lies_in_its_folder() {
    let dir = fixture();
    let mut harness = open_recording(dir.path(), &RecordingDesktop::default());
    drop(menu(&mut harness, "song.mp3", "Filter"));
    settle(&mut harness);
    let searched = harness.get_by_role(Role::TextInput).value().unwrap_or_default();
    assert_eq!(searched, search::quoted(format!("{}\\", data(dir.path(), "music"))));
    assert!(visible(&harness, "song.mp3") && !visible(&harness, "Report.txt"));
}
