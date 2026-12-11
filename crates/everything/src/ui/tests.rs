mod hidden;
mod live;
mod look;
mod map;
mod map_look;
mod map_measure;
mod remove;
mod rescan;
mod rows;
mod screenshot;
mod scroll;
mod scroll_map;
mod settings;
mod strip;
mod table;
mod tray;
mod unreadable;
mod window;

use alloc::sync::Arc;
use core::time::Duration;
use std::path::{Path, PathBuf};

use eframe::egui::accesskit::Role;
use eframe::egui::{self, ViewportCommand, ViewportId};
use eframe::egui_wgpu::WgpuSetup;
use eframe::egui_wgpu::wgpu::Backends;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, Layouts, Platform};
use crate::app::controller::Controller;
use crate::app::indexer::Indexer;
use crate::app::jobs::Spawner;
use crate::app::measure::Measurer;
use crate::app::removal::Removals;
use crate::domain::index::NAMES_BUDGET;
use crate::domain::placement::Placement;
use crate::domain::settings::{Settings, SettingsDraft};
use crate::system::cache::IndexCache;
use crate::system::scan::DiskScanner;
use crate::system::store::{LayoutStore, SettingsStore};
use crate::system::tray::Tray;
use crate::system::wake::Wake;
use crate::test_support::{
    FakeClock, FakeSummons, FakeTray, FakeWatcher, HeldSpawner, InlineSpawner, RecordingDesktop,
    RecordingRemover, tree,
};
use crate::ui::Start;
use crate::ui::format::Formatter;

pub(super) const FRAME: f32 = 1.0 / 60.0;

fn store(dir: &Path) -> SettingsStore {
    SettingsStore::in_dir(&dir.join("appdata"))
}

fn prepare(dir: &Path, roots: &[&Path]) {
    let mut draft = SettingsDraft::new(&Settings::default());
    *draft.roots_mut() =
        roots.iter().map(|root| root.display().to_string()).collect::<Vec<_>>().join("\n");
    store(dir).save(&Settings::default(), &draft.parse().expect("valid")).expect("saves");
}

fn open(dir: &Path) -> Harness<'static, EverythingApp> {
    open_with(dir, Box::new(InlineSpawner))
}

fn open_with(dir: &Path, spawner: Box<dyn Spawner>) -> Harness<'static, EverythingApp> {
    open_started(dir, spawner, Start::Normal)
}

fn app(dir: &Path, spawner: Box<dyn Spawner>, start: Start) -> EverythingApp {
    let clock = FakeClock::default();
    let indexer = indexer(dir, spawner, &FakeWatcher::default(), &clock);
    app_with(dir, indexer, start, platform(RecordingDesktop::default(), None, &clock))
}

fn inline(dir: &Path, clock: &FakeClock) -> Indexer {
    indexer(dir, Box::new(InlineSpawner), &FakeWatcher::default(), clock)
}

fn indexer(
    dir: &Path,
    spawner: Box<dyn Spawner>,
    watcher: &FakeWatcher,
    clock: &FakeClock,
) -> Indexer {
    let cache = IndexCache::in_dir(&dir.join("appdata"));
    let shared = Arc::new(clock.clone());
    Indexer::new(
        (cache, Arc::new(DiskScanner)),
        spawner,
        Box::new(watcher.clone()),
        shared,
        NAMES_BUDGET,
    )
}

fn layouts(dir: &Path) -> LayoutStore {
    LayoutStore::in_dir(&dir.join("appdata"))
}

fn measurer() -> Measurer {
    Measurer::new(Box::new(InlineSpawner), Wake::new(|| {}))
}

fn removals() -> Removals {
    Removals::new(Arc::new(RecordingRemover::default()), Box::new(InlineSpawner), Wake::new(|| {}))
}

fn platform(desktop: RecordingDesktop, tray: Option<FakeTray>, clock: &FakeClock) -> Platform {
    Platform {
        clock: Arc::new(clock.clone()),
        desktop: Box::new(desktop),
        measurer: measurer(),
        removals: removals(),
        summons: Box::new(FakeSummons::default()),
        tray: tray.map(|fake| -> Box<dyn Tray> { Box::new(fake) }),
    }
}

fn app_with(dir: &Path, indexer: Indexer, start: Start, platform: Platform) -> EverythingApp {
    let controller = Controller::new(store(dir), indexer);
    let layouts = Layouts::load(LayoutStore::in_dir(&dir.join("appdata")));
    EverythingApp::new(controller, layouts, Formatter::utc(), start, platform)
}

fn open_watched(
    dir: &Path,
    spawner: Box<dyn Spawner>,
    watcher: &FakeWatcher,
    clock: &FakeClock,
    step: f32,
) -> Harness<'static, EverythingApp> {
    let shown = platform(RecordingDesktop::default(), None, clock);
    let app = app_with(dir, indexer(dir, spawner, watcher, clock), Start::Normal, shown);
    let mut harness = Harness::builder().with_step_dt(step).build_eframe(move |_creation| app);
    settle(&mut harness);
    harness
}

fn elapse(harness: &mut Harness<'_, EverythingApp>, clock: &FakeClock, steps: usize, step: f32) {
    for _frame in 0..steps {
        clock.advance(Duration::from_secs_f32(step));
        harness.step();
    }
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

// Hovers a node until egui shows its tooltip, half a second later: 36 frames last that long even at
// 60 a second, the shortest step a test window takes.
fn hover_for_tip(harness: &mut Harness<'_, EverythingApp>, node: &str) {
    harness.get_by_label(node).hover();
    harness.run_steps(36);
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
    for size in ["19 B", "20 B", "24 B"] {
        assert!(visible(&harness, size), "{size} is shown");
    }
}

#[test]
fn large_counts_are_grouped_with_apostrophes() {
    let names: Vec<String> =
        (0..1000_u32).map(|number| format!("many/file-{number}.txt")).collect();
    let dir = tree(&names.iter().map(String::as_str).collect::<Vec<_>>());
    prepare(dir.path(), &[&dir.path().join("many")]);
    let harness = open(dir.path());
    assert!(harness.query_by_label("1'001 objects").is_some());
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
    harness.get_by_role_and_label(Role::ColumnHeader, "Size").click();
    settle(&mut harness);
    assert!(
        harness.query_by_role_and_label(Role::ColumnHeader, "Size, sorted ascending").is_some()
    );
    assert_eq!(row_order(&harness, &files), ["song.mp3", "Report.txt", "report-old.txt"]);
    harness.get_by_role_and_label(Role::ColumnHeader, "Size, sorted ascending").click();
    settle(&mut harness);
    assert!(
        harness.query_by_role_and_label(Role::ColumnHeader, "Size, sorted descending").is_some()
    );
    assert_eq!(row_order(&harness, &files), ["report-old.txt", "Report.txt", "song.mp3"]);
}

#[test]
fn unreadable_locations_are_counted_in_the_status_bar() {
    let dir = fixture();
    let missing = dir.path().join("missing");
    prepare(dir.path(), &[&dir.path().join("data"), &missing]);
    let harness = open(dir.path());
    assert!(harness.query_by_label("6 objects").is_some());
    assert!(harness.query_by_role_and_label(Role::Link, "1 not readable").is_some());
}

#[test]
fn progress_is_shown_while_indexing_and_results_replace_it() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let spawner = HeldSpawner::default();
    let mut harness = open_with(dir.path(), Box::new(spawner.clone()));
    assert_eq!(format!("{spawner:?}"), "HeldSpawner(2 jobs)", "loading and scanning");
    assert!(harness.query_by_label("Indexing\u{2026} 0 entries so far").is_some());
    spawner.run_all();
    settle(&mut harness);
    assert!(harness.query_by_label("6 objects").is_some());
}

#[test]
fn a_saved_index_is_listed_while_the_scan_updates_it() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    drop(open(dir.path()));
    let spawner = HeldSpawner::default();
    let mut harness = open_with(dir.path(), Box::new(spawner.clone()));
    spawner.run(0);
    settle(&mut harness);
    let updating = "6 objects | updating the index\u{2026} 0 entries so far";
    assert!(harness.query_by_label(updating).is_some());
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
fn hovering_the_unreadable_count_lists_the_locations() {
    let dir = fixture();
    let missing = dir.path().join("missing");
    prepare(dir.path(), &[&dir.path().join("data"), &missing]);
    let mut harness = open(dir.path());
    hover_for_tip(&mut harness, "1 not readable");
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
fn the_window_has_its_title_size_and_icon_and_hidden_and_minimized_ones_open_without_focus() {
    let viewport = |start| super::start::options(start, Placement::default()).viewport;
    let normal = viewport(Start::Normal);
    assert_eq!(normal.title.as_deref(), Some("everything"));
    assert_eq!(normal.inner_size, Some(egui::vec2(960.0, 600.0)));
    assert_eq!(normal.icon.map(|icon| (icon.width, icon.height)), Some((32, 32)));
    assert_eq!(normal.active, None);
    assert_eq!(viewport(Start::Minimized).active, Some(false));
    let hidden = viewport(Start::Hidden);
    assert_eq!(hidden.active, Some(false));
    assert_eq!(hidden.taskbar, Some(false));
    assert_eq!(hidden.position, Some(egui::pos2(-32_000.0, -32_000.0)));
}

#[test]
fn the_window_is_drawn_through_direct3d_12_whatever_the_graphics_card() {
    let setup = super::start::options(Start::Normal, Placement::default()).wgpu_options.wgpu_setup;
    let WgpuSetup::CreateNew(created) = setup else { panic!("the window creates its own device") };
    assert_eq!(created.instance_descriptor.backends, Backends::DX12);
}
