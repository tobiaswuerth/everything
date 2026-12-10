use std::fs;

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers, Theme};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, fixture, open, open_with, prepare, settle, store, visible};
use crate::domain::settings::{Settings, SettingsDraft, Theme as StoredTheme};
use crate::test_support::{HeldSpawner, write_file};

const NAMES_LABEL: &str = "Excluded names";

fn replace_excluded_names(harness: &mut Harness<'_, EverythingApp>, text: &str) {
    harness.get_by_label("Settings").click();
    settle(harness);
    harness.get_by_role_and_label(Role::MultilineTextInput, NAMES_LABEL).focus();
    settle(harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    settle(harness);
    harness.get_by_role_and_label(Role::MultilineTextInput, NAMES_LABEL).type_text(text);
    settle(harness);
}

#[test]
fn saving_an_excluded_name_rescans_and_survives_a_restart() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    replace_excluded_names(&mut harness, "music");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Save").is_none(), "the dialog closes");
    assert!(!visible(&harness, "song.mp3"));
    assert!(visible(&harness, "site.py"), ".venv is no longer excluded");
    drop(harness);
    let restarted = open(dir.path());
    assert!(!visible(&restarted, "song.mp3"));
    assert!(visible(&restarted, "site.py"));
}

#[test]
fn clicking_settings_again_keeps_the_edits_of_the_open_dialog() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    replace_excluded_names(&mut harness, "music");
    harness.get_by_role_and_label(Role::Button, "Settings").click();
    settle(&mut harness);
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(!visible(&harness, "song.mp3"), "the edit was saved");
}

#[test]
fn a_long_exclusion_list_keeps_save_within_reach() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let names: Vec<String> = (0..60_u32).map(|number| format!("cache-{number}")).collect();
    replace_excluded_names(&mut harness, &format!("music\n{}", names.join("\n")));
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Save").is_none(), "the dialog closes");
    assert!(!visible(&harness, "song.mp3"));
}

#[test]
fn a_long_invalid_pattern_is_shown_shortened_and_save_stays_within_reach() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    replace_excluded_names(&mut harness, &format!("[{}", "a".repeat(20_000)));
    harness.get_by_label("Save").click();
    settle(&mut harness);
    let error = harness.get_by_label_contains("invalid pattern \"[aaa");
    let length = error.value().unwrap_or_default().chars().count();
    assert!(length < 400, "shortened, but {length} characters");
    let bottom = harness.ctx.content_rect().max.y;
    assert!(harness.get_by_label("Save").rect().max.y <= bottom, "Save is on screen");
    harness.get_by_label("Cancel").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Save").is_none());
}

#[test]
fn a_long_invalid_pattern_in_the_file_is_shown_shortened_in_the_status_bar() {
    let dir = fixture();
    let toml = format!("exclude_names = [\"[{}\"]\n", "a".repeat(20_000));
    write_file(&dir.path().join("appdata").join("settings.toml"), toml.as_bytes());
    let harness = open_with(dir.path(), Box::new(HeldSpawner::default()));
    let status = harness.get_by_label_contains("invalid pattern \"[aaa");
    let length = status.value().unwrap_or_default().chars().count();
    assert!(length < 400, "shortened, but {length} characters");
}

#[test]
fn saving_over_a_settings_file_that_does_not_load_is_refused() {
    let dir = fixture();
    let path = dir.path().join("appdata").join("settings.toml");
    let broken = "# my notes\nroots = [\"D:\\\\x\"\n";
    write_file(&path, broken.as_bytes());
    let mut harness = open_with(dir.path(), Box::new(HeldSpawner::default()));
    let complaint = "is not valid; fix or delete it";
    assert_eq!(harness.query_all_by_label_contains(complaint).count(), 1, "the status bar says so");
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert_eq!(harness.query_all_by_label_contains(complaint).count(), 2, "the dialog says so too");
    assert!(harness.query_by_label("Save").is_some(), "the dialog stays open");
    assert_eq!(fs::read_to_string(&path).expect("kept"), broken);
}

#[test]
fn a_settings_file_fixed_while_the_dialog_is_open_is_kept_and_used() {
    let dir = fixture();
    let path = dir.path().join("appdata").join("settings.toml");
    write_file(&path, b"roots = [\"unclosed\"\n");
    let mut harness = open_with(dir.path(), Box::new(HeldSpawner::default()));
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    fs::remove_file(&path).expect("the user removes the broken file");
    let mut fixed = SettingsDraft::new(&Settings::default());
    *fixed.roots_mut() = dir.path().join("data").display().to_string();
    *fixed.theme_mut() = StoredTheme::Dark;
    store(dir.path()).save(&Settings::default(), &fixed.parse().expect("valid")).expect("fixed");
    let before = fs::read(&path).expect("fixed file");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label_contains("was changed by another program").is_some());
    assert_eq!(fs::read(&path).expect("kept"), before);
    assert_eq!(harness.ctx.theme(), Theme::Dark, "the fixed file is in use");
    assert_eq!(harness.query_all_by_label_contains("is not valid").count(), 0);
}

#[test]
fn after_a_change_by_another_program_the_dialog_shows_the_current_contents() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    let mut other = SettingsDraft::new(&Settings::default());
    *other.roots_mut() = dir.path().join("data").display().to_string();
    *other.exclude_names_mut() = "music".to_owned();
    let theirs = other.parse().expect("valid");
    let current = store(dir.path()).load().expect("loads");
    store(dir.path()).save(&current, &theirs).expect("another program saves");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label_contains("the fields now show its current contents").is_some());
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(
        harness.query_by_label("Save").is_none(),
        "saving the shown contents closes the dialog"
    );
    assert_eq!(store(dir.path()).load().expect("loads"), theirs, "their settings survive");
    assert!(!visible(&harness, "song.mp3"));
}

#[test]
fn an_invalid_pattern_is_shown_and_nothing_is_saved() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let before =
        fs::read_to_string(dir.path().join("appdata").join("settings.toml")).expect("saved");
    let mut harness = open(dir.path());
    replace_excluded_names(&mut harness, "[");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label_contains("invalid pattern \"[\"").is_some());
    let after = fs::read_to_string(dir.path().join("appdata").join("settings.toml")).expect("kept");
    assert_eq!(after, before);
    harness.get_by_label("Cancel").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Save").is_none());
    assert!(visible(&harness, "song.mp3"));
}

#[test]
fn save_failures_are_shown_in_the_dialog() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    fs::remove_file(dir.path().join("appdata").join("settings.toml")).expect("remove");
    fs::create_dir_all(dir.path().join("appdata").join("settings.toml")).expect("block the file");
    replace_excluded_names(&mut harness, "x");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert!(harness.query_by_label_contains("could not access").is_some());
}

#[test]
fn the_theme_starts_light_switches_to_dark_on_save_and_stays_dark() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    assert_eq!(harness.ctx.theme(), Theme::Light);
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    harness.get_by_label("Dark").click();
    settle(&mut harness);
    assert_eq!(harness.ctx.theme(), Theme::Light, "nothing changes before Save");
    harness.get_by_label("Save").click();
    settle(&mut harness);
    assert_eq!(harness.ctx.theme(), Theme::Dark);
    assert!(visible(&harness, "song.mp3"));
    drop(harness);
    let restarted = open(dir.path());
    assert_eq!(restarted.ctx.theme(), Theme::Dark);
}

#[test]
fn typing_goes_to_the_search_box_except_while_settings_are_open() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    harness.get_by_label("Settings").click();
    settle(&mut harness);
    harness.event(Event::Text("zzz".to_owned()));
    settle(&mut harness);
    assert!(harness.query_by_label("6 objects").is_some(), "the search box stays untouched");
    harness.get_by_label("Cancel").click();
    settle(&mut harness);
    harness.event(Event::Text("song".to_owned()));
    settle(&mut harness);
    assert!(harness.query_by_label("1 objects").is_some(), "the search box has focus again");
}
