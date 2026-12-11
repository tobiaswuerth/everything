use alloc::sync::Arc;
use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{
    EverythingApp, Start, app_with, fixture, inline, platform, prepare, settle, type_into_search,
    visible,
};
use crate::app::jobs::Spawner;
use crate::app::removal::Removals;
use crate::system::wake::Wake;
use crate::test_support::{
    FailingSpawner, FakeClock, HeldSpawner, InlineSpawner, RecordingDesktop, RecordingRemover, tree,
};

const RECYCLE: &str = "Move to Recycle Bin";
const PERMANENTLY: &str = "Delete permanently";
const NAMES: &str = "Excluded names";

fn window(
    dir: &Path,
    remover: &RecordingRemover,
    spawner: Box<dyn Spawner>,
) -> Harness<'static, EverythingApp> {
    prepare(dir, &[&dir.join("data")]);
    let clock = FakeClock::default();
    let mut shown = platform(RecordingDesktop::default(), None, &clock);
    shown.removals = Removals::new(Arc::new(remover.clone()), spawner, Wake::new(|| {}));
    let app = app_with(dir, inline(dir, &clock), Start::Normal, shown);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    harness
}

fn press(harness: &mut Harness<'_, EverythingApp>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    settle(harness);
}

fn click(harness: &mut Harness<'_, EverythingApp>, label: &str, modifiers: Modifiers) {
    harness.get_by_label(label).click_modifiers(modifiers);
    settle(harness);
}

fn answer(harness: &mut Harness<'_, EverythingApp>, button: &str) {
    harness.get_by_role_and_label(Role::Button, button).click();
    settle(harness);
}

fn entry(dir: &Path, path: &str) -> String {
    dir.join("data").join(path).display().to_string()
}

#[test]
fn delete_asks_before_it_moves_the_selected_row_to_the_recycle_bin() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(visible(&harness, "Move song.mp3 to the Recycle Bin?"));
    assert_eq!(remover.calls(), Vec::<String>::new(), "nothing before the answer");
    answer(&mut harness, RECYCLE);
    assert_eq!(remover.calls(), [format!("Recycle {}", entry(dir.path(), r"music\song.mp3"))]);
    assert!(!visible(&harness, "Move song.mp3 to the Recycle Bin?"));
}

#[test]
fn shift_delete_asks_before_it_deletes_for_good_and_only_a_click_answers() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "Report.txt", Modifiers::NONE);
    click(&mut harness, "song.mp3", Modifiers::COMMAND);
    press(&mut harness, Modifiers::SHIFT, Key::Delete);
    assert!(visible(&harness, "Delete these 2 items permanently? This cannot be undone."));
    let named = |name: &str| harness.query_all_by_label(name).count();
    assert_eq!((named("Report.txt"), named("song.mp3")), (2, 2), "in the list and the dialog");
    assert!(harness.query_by_label_contains("more").is_none(), "all of them named");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(remover.calls(), Vec::<String>::new(), "Enter does not delete for good");
    answer(&mut harness, PERMANENTLY);
    let report = format!("Permanent {}", entry(dir.path(), r"docs\Report.txt"));
    let song = format!("Permanent {}", entry(dir.path(), r"music\song.mp3"));
    assert_eq!(remover.calls(), [report, song]);
}

#[test]
fn enter_answers_the_recycle_bin_question_and_cancel_or_escape_delete_nothing() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    let question = "Move song.mp3 to the Recycle Bin?";
    click(&mut harness, "song.mp3", Modifiers::NONE);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    answer(&mut harness, "Cancel");
    assert!(!visible(&harness, question));
    press(&mut harness, Modifiers::NONE, Key::Delete);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(!visible(&harness, question));
    assert_eq!(remover.calls(), Vec::<String>::new());
    press(&mut harness, Modifiers::NONE, Key::Delete);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(remover.calls(), [format!("Recycle {}", entry(dir.path(), r"music\song.mp3"))]);
}

#[test]
fn a_folder_and_what_it_holds_are_asked_for_and_deleted_once() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "Report.txt", Modifiers::NONE);
    click(&mut harness, "docs", Modifiers::COMMAND);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    answer(&mut harness, RECYCLE);
    assert_eq!(remover.calls(), [format!("Recycle {}", entry(dir.path(), "docs"))]);
}

#[test]
fn more_than_five_items_are_named_up_to_five_and_the_rest_counted() {
    let names = ["a1.txt", "a2.txt", "a3.txt", "a4.txt", "a5.txt", "a6.txt", "a7.txt"];
    let dir = tree(&names.map(|name| format!("data/{name}")).each_ref().map(String::as_str));
    let mut harness = window(dir.path(), &RecordingRemover::default(), Box::new(InlineSpawner));
    click(&mut harness, "a1.txt", Modifiers::NONE);
    click(&mut harness, "a7.txt", Modifiers::SHIFT);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(visible(&harness, "Move these 7 items to the Recycle Bin?"));
    assert!(names.iter().take(5).all(|name| harness.query_all_by_label(name).count() == 2));
    assert_eq!(harness.query_all_by_label("a6.txt").count(), 1, "only in the list");
    assert!(visible(&harness, "and 2 more"));
}

#[test]
fn delete_with_nothing_selected_or_in_the_search_box_asks_nothing() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(harness.query_by_label_contains("Recycle Bin?").is_none(), "nothing selected");
    click(&mut harness, "song.mp3", Modifiers::NONE);
    type_into_search(&mut harness, "songs");
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some("song"));
    assert!(harness.query_by_label_contains("Recycle Bin?").is_none(), "the search box has it");
}

#[test]
fn a_deletion_that_left_items_behind_says_so_in_the_status_bar() {
    let dir = fixture();
    let mut harness = window(dir.path(), &RecordingRemover::failing(), Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    press(&mut harness, Modifiers::SHIFT, Key::Delete);
    answer(&mut harness, PERMANENTLY);
    let left = "could not delete: 1 of 2 items were not deleted";
    assert!(harness.query_by_label_contains(left).is_some());
}

#[test]
fn a_deletion_that_could_not_start_says_so_in_the_status_bar() {
    let dir = fixture();
    let mut harness = window(dir.path(), &RecordingRemover::default(), Box::new(FailingSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    answer(&mut harness, RECYCLE);
    let refused = "could not start deleting: no threads left";
    assert!(harness.query_by_label_contains(refused).is_some());
}

#[test]
fn a_deletion_that_went_through_clears_what_the_last_one_said() {
    let (dir, remover) = (fixture(), RecordingRemover::failing());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    answer(&mut harness, RECYCLE);
    let said = "could not move to the Recycle Bin: 1 of 2 items were not deleted";
    assert!(harness.query_by_label_contains(said).is_some());
    remover.heal();
    press(&mut harness, Modifiers::NONE, Key::Delete);
    answer(&mut harness, RECYCLE);
    assert!(harness.query_by_label_contains("could not").is_none());
}

#[test]
fn typing_after_a_row_was_clicked_goes_on_with_the_search() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    harness.event(Event::Text("so".to_owned()));
    settle(&mut harness);
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some("so"));
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(harness.query_by_label_contains("Recycle Bin?").is_none(), "the search has the keys");
}

#[test]
fn keys_typed_into_the_settings_after_a_row_was_clicked_stay_there() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    harness.get_by_role_and_label(Role::Button, "Settings").click();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::MultilineTextInput, NAMES).focus();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::MultilineTextInput, NAMES).type_text("x");
    settle(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(harness.query_by_label_contains("Recycle Bin?").is_none(), "the field has the keys");
    let field = harness.get_by_role_and_label(Role::MultilineTextInput, NAMES).value();
    assert!(field.is_some_and(|text| text.contains('x')), "typed into the field");
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some(""));
}

#[test]
fn delete_while_the_settings_are_open_asks_nothing() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    harness.get_by_role_and_label(Role::Button, "Settings").click();
    settle(&mut harness);
    harness.get_by_label("Theme").click();
    settle(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(
        harness.query_by_label_contains("Recycle Bin?").is_none(),
        "the settings have the keys"
    );
}

#[test]
fn a_failure_reported_in_the_frame_of_a_later_success_still_shows() {
    let (dir, remover, held) = (fixture(), RecordingRemover::failing(), HeldSpawner::default());
    let mut harness = window(dir.path(), &remover, Box::new(held.clone()));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    for _removal in 0..2_u8 {
        press(&mut harness, Modifiers::NONE, Key::Delete);
        answer(&mut harness, RECYCLE);
    }
    held.run(0);
    remover.heal();
    held.run(0);
    settle(&mut harness);
    let said = "could not move to the Recycle Bin: 1 of 2 items were not deleted";
    assert!(harness.query_by_label_contains(said).is_some());
}

#[test]
fn typing_while_the_question_is_open_goes_nowhere() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    harness.event(Event::Text("rep".to_owned()));
    settle(&mut harness);
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some(""));
    assert!(visible(&harness, "Move song.mp3 to the Recycle Bin?"));
}

// A window that lags gets both keys in one frame: the question was never seen, so Enter is no answer.
#[test]
fn enter_in_the_frame_that_opens_the_question_does_not_answer_it() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    click(&mut harness, "song.mp3", Modifiers::NONE);
    for key in [Key::Delete, Key::Enter] {
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            let event = Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            harness.input_mut().events.push(event);
        }
    }
    harness.step();
    settle(&mut harness);
    assert!(visible(&harness, "Move song.mp3 to the Recycle Bin?"));
    assert_eq!(remover.calls(), Vec::<String>::new());
}

#[test]
fn the_search_box_has_the_keys_again_once_the_settings_close() {
    let (dir, remover) = (fixture(), RecordingRemover::default());
    let mut harness = window(dir.path(), &remover, Box::new(InlineSpawner));
    type_into_search(&mut harness, "abc");
    harness.get_by_role_and_label(Role::Button, "Settings").click();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::MultilineTextInput, NAMES).focus();
    settle(&mut harness);
    answer(&mut harness, "Cancel");
    press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert_eq!(harness.get_by_role(Role::TextInput).value().as_deref(), Some("ab"));
}
