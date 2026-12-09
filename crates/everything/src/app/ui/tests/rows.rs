use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Modifiers, OutputCommand};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, FRAME, app_with, fixture, inline, platform, prepare, settle};
use crate::app::cli::Start;
use crate::test_support::RecordingDesktop;

const HUMAN_PAUSE_FRAMES: usize = 30;

fn open_recording(dir: &Path, desktop: &RecordingDesktop) -> Harness<'static, EverythingApp> {
    prepare(dir, &[&dir.join("data")]);
    let app = app_with(dir, inline(dir), Start::Normal, platform(desktop.clone(), None));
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
fn a_shell_that_cannot_start_is_reported() {
    let dir = fixture();
    let mut harness = open_recording(dir.path(), &RecordingDesktop::failing());
    drop(menu(&mut harness, "song.mp3", "Open"));
    assert!(harness.query_by_label_contains("could not start Explorer: no shell").is_some());
}
