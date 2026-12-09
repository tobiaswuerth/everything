use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Event, Key, Modifiers, Theme, ViewportCommand, ViewportId};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::EverythingApp;
use crate::app::cli::Start;
use crate::app::controller::Controller;
use crate::app::controller::Spawner;
use crate::app::format::Formatter;
use crate::domain::index::MAX_NAME_BYTES;
use crate::domain::settings::{Settings, SettingsDraft};
use crate::system::store::SettingsStore;
use crate::test_support::{HeldSpawner, InlineSpawner, tree, write_file};

const NAMES_LABEL: &str = "Excluded names (globs such as .venv or *.tmp)";

fn store(dir: &Path) -> SettingsStore {
    SettingsStore::in_dir(&dir.join("appdata"))
}

fn prepare(dir: &Path, roots: &[&Path]) {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() =
        roots.iter().map(|root| root.display().to_string()).collect::<Vec<_>>().join("\n");
    store(dir).save(&draft.parse().expect("valid")).expect("saves");
}

fn open(dir: &Path) -> Harness<'static, EverythingApp> {
    open_with(dir, Box::new(InlineSpawner))
}

fn open_with(dir: &Path, spawner: Box<dyn Spawner>) -> Harness<'static, EverythingApp> {
    open_started(dir, spawner, Start::Normal)
}

fn app(dir: &Path, spawner: Box<dyn Spawner>, start: Start) -> EverythingApp {
    let controller = Controller::new(store(dir), spawner, MAX_NAME_BYTES);
    EverythingApp::new(controller, Formatter::utc(), start)
}

fn open_started(
    dir: &Path,
    spawner: Box<dyn Spawner>,
    start: Start,
) -> Harness<'static, EverythingApp> {
    let app = app(dir, spawner, start);
    let mut harness = Harness::new_eframe(move |_creation| app);
    settle(&mut harness);
    harness
}

fn startup_commands(start: Start) -> Vec<ViewportCommand> {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let app = app(dir.path(), Box::new(InlineSpawner), start);
    let mut harness = Harness::builder().with_max_steps(0).build_eframe(move |_creation| app);
    let mut commands = Vec::new();
    for _frame in 0..4_u8 {
        if let Some(root) = harness.output().viewport_output.get(&ViewportId::ROOT) {
            commands.extend(root.commands.iter().cloned());
        }
        harness.step();
    }
    commands
}

fn settle(harness: &mut Harness<'_, EverythingApp>) {
    let _frames = harness.run();
}

fn fixture() -> tempfile::TempDir {
    tree(&[
        "data/docs/Report.txt",
        "data/docs/report-old.txt",
        "data/music/song.mp3",
        "data/.venv/lib/site.py",
    ])
}

fn visible(harness: &Harness<'_, EverythingApp>, name: &str) -> bool {
    harness.query_by_label(name).is_some()
}

fn row_order(harness: &Harness<'_, EverythingApp>, names: &[&str]) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = names
        .iter()
        .map(|&name| (harness.get_by_label(name).rect().min.y, name.to_owned()))
        .collect();
    rows.sort_by(|left, right| left.0.total_cmp(&right.0));
    rows.into_iter().map(|row| row.1).collect()
}

fn type_into_search(harness: &mut Harness<'_, EverythingApp>, text: &str) {
    harness.get_by_role(Role::TextInput).type_text(text);
    settle(harness);
}

#[test]
fn on_start_every_entry_is_listed_with_a_count() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let harness = open(dir.path());
    for name in ["docs", "Report.txt", "report-old.txt", "music", "song.mp3"] {
        assert!(visible(&harness, name), "{name} is listed");
    }
    assert!(!visible(&harness, "site.py"), "default exclusions apply");
    assert!(harness.query_by_label("6 objects").is_some());
    assert_eq!(harness.query_all_by_label("1 KB").count(), 3);
}

#[test]
fn typing_filters_by_every_term_ignoring_case() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    type_into_search(&mut harness, "REPORT");
    assert!(visible(&harness, "Report.txt") && visible(&harness, "report-old.txt"));
    assert!(!visible(&harness, "song.mp3"));
    assert!(harness.query_by_label("2 objects").is_some());
    type_into_search(&mut harness, " old");
    assert!(!visible(&harness, "Report.txt") && visible(&harness, "report-old.txt"));
}

#[test]
fn a_term_with_a_separator_searches_full_paths() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    type_into_search(&mut harness, "music\\");
    assert!(visible(&harness, "song.mp3"));
    assert!(harness.query_by_label("1 objects").is_some());
}

#[test]
fn clicking_a_header_sorts_and_clicking_again_reverses() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    let files = ["Report.txt", "report-old.txt", "song.mp3"];
    assert_eq!(row_order(&harness, &files), ["report-old.txt", "Report.txt", "song.mp3"]);
    harness.get_by_label("Size").click();
    settle(&mut harness);
    assert!(visible(&harness, "Size ^"));
    assert_eq!(row_order(&harness, &files), ["song.mp3", "Report.txt", "report-old.txt"]);
    harness.get_by_label("Size ^").click();
    settle(&mut harness);
    assert!(visible(&harness, "Size v"));
    assert_eq!(row_order(&harness, &files), ["report-old.txt", "Report.txt", "song.mp3"]);
}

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
fn saving_over_a_settings_file_that_does_not_load_is_refused() {
    let dir = fixture();
    let path = dir.path().join("appdata").join("settings.toml");
    fs::create_dir_all(dir.path().join("appdata")).expect("folder");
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
    fs::create_dir_all(dir.path().join("appdata")).expect("folder");
    let toml = format!("exclude_names = [\"[{}\"]\n", "a".repeat(20_000));
    write_file(&dir.path().join("appdata").join("settings.toml"), toml.as_bytes());
    let harness = open_with(dir.path(), Box::new(HeldSpawner::default()));
    let status = harness.get_by_label_contains("invalid pattern \"[aaa");
    let length = status.value().unwrap_or_default().chars().count();
    assert!(length < 400, "shortened, but {length} characters");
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
fn unreadable_locations_are_counted_in_the_status_bar() {
    let dir = fixture();
    let missing = dir.path().join("missing");
    prepare(dir.path(), &[&dir.path().join("data"), &missing]);
    let harness = open(dir.path());
    assert!(harness.query_by_label("6 objects | 1 not readable").is_some());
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
fn progress_is_shown_while_indexing_and_results_replace_it() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let spawner = HeldSpawner::default();
    let mut harness = open_with(dir.path(), Box::new(spawner.clone()));
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(1 jobs)");
    assert!(harness.query_by_label("Indexing\u{2026} 0 entries so far").is_some());
    spawner.run_all();
    settle(&mut harness);
    assert!(harness.query_by_label("6 objects").is_some());
}

#[test]
fn overlapping_roots_list_every_entry_once() {
    let dir = fixture();
    let data = dir.path().join("data");
    let upper = PathBuf::from(data.display().to_string().to_uppercase());
    let roots = [data.clone(), data.join("docs"), upper, data.join("music").join("..")];
    prepare(dir.path(), &roots.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    let harness = open(dir.path());
    assert!(harness.query_by_label("6 objects").is_some());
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

#[test]
fn hovering_the_unreadable_count_lists_the_locations() {
    let dir = fixture();
    let missing = dir.path().join("missing");
    prepare(dir.path(), &[&dir.path().join("data"), &missing]);
    let mut harness = open(dir.path());
    harness.get_by_label("6 objects | 1 not readable").hover();
    harness.run_steps(60);
    assert!(harness.query_by_label(&missing.display().to_string()).is_some());
}

#[test]
fn a_minimized_start_still_indexes_and_lists_everything() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let harness = open_started(dir.path(), Box::new(InlineSpawner), Start::Minimized);
    assert!(harness.query_by_label("6 objects").is_some());
    assert!(visible(&harness, "song.mp3"));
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
fn only_a_minimized_start_asks_to_minimize_and_only_once() {
    let minimize = ViewportCommand::Minimized(true);
    let minimized = startup_commands(Start::Minimized);
    assert_eq!(minimized.iter().filter(|&command| *command == minimize).count(), 1);
    assert!(!startup_commands(Start::Hidden).contains(&minimize));
    assert!(!startup_commands(Start::Normal).contains(&minimize));
}

#[test]
fn a_hidden_start_still_indexes_and_lists_everything() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let harness = open_started(dir.path(), Box::new(InlineSpawner), Start::Hidden);
    assert!(harness.query_by_label("6 objects").is_some());
}

#[test]
fn hidden_and_minimized_windows_open_without_focus() {
    let base = || egui::ViewportBuilder::default();
    assert_eq!(super::placed(base(), Start::Normal).active, None);
    assert_eq!(super::placed(base(), Start::Minimized).active, Some(false));
    let hidden = super::placed(base(), Start::Hidden);
    assert_eq!(hidden.active, Some(false));
    assert_eq!(hidden.taskbar, Some(false));
    assert_eq!(hidden.position, Some(egui::pos2(-32_000.0, -32_000.0)));
}
