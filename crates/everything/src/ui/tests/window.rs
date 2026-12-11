use std::path::Path;

use eframe::egui::accesskit::Role;
use eframe::egui::{Context, RawInput, Rect, ViewportCommand, ViewportId, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{
    EverythingApp, FRAME, app_with, elapse, fixture, inline, layouts, platform, prepare, settle,
};
use crate::domain::layout::Layout;
use crate::domain::placement::Placement;
use crate::system::win32::HiddenWindow;
use crate::test_support::{FakeClock, FakeTray, RecordingDesktop, write_file};
use crate::ui::Layouts;
use crate::ui::Start;
use crate::ui::start::{keep_on_screen, options};

// A window is saved once it has held still this long, so dragging an edge writes the file once.
const SETTLED: usize = 40;
const RESTLESS: usize = 20;

struct Shown {
    clock: FakeClock,
    harness: Harness<'static, EverythingApp>,
}

impl Shown {
    fn docked(dir: &Path, tray: Option<FakeTray>) -> Self {
        Self::started(dir, tray, Start::Normal)
    }

    fn new(dir: &Path) -> Self {
        Self::docked(dir, None)
    }

    // The window as Windows reports it: its outer corner, its inner size, and its state.
    fn report(&mut self, corner: [f32; 2], size: [f32; 2], maximized: bool, minimized: bool) {
        let input = self.harness.input_mut();
        let root = input.viewports.get_mut(&ViewportId::ROOT).expect("the window");
        root.outer_rect =
            Some(Rect::from_min_size(pos2(corner[0], corner[1]), vec2(size[0], size[1])));
        root.inner_rect =
            Some(Rect::from_min_size(pos2(corner[0], corner[1]), vec2(size[0], size[1])));
        root.maximized = Some(maximized);
        root.minimized = Some(minimized);
        self.wait(1);
    }

    fn started(dir: &Path, tray: Option<FakeTray>, start: Start) -> Self {
        prepare(dir, &[&dir.join("data")]);
        let clock = FakeClock::default();
        let shown = platform(RecordingDesktop::default(), tray, &clock);
        let app = app_with(dir, inline(dir, &clock), start, shown);
        let mut harness = Harness::builder().with_step_dt(FRAME).build_eframe(move |_creation| app);
        settle(&mut harness);
        Self { clock, harness }
    }

    fn wait(&mut self, frames: usize) {
        elapse(&mut self.harness, &self.clock, frames, FRAME);
    }
}

fn saved(dir: &Path) -> Placement {
    layouts(dir).load().expect("loads").window()
}

fn kept(placement: Placement) -> (Option<[f32; 2]>, [f32; 2], bool) {
    (placement.corner(), placement.size(), placement.maximized())
}

#[test]
fn the_window_size_and_place_are_kept_once_it_holds_still() {
    let dir = fixture();
    let mut shown = Shown::new(dir.path());
    shown.report([120.0, 80.0], [1000.0, 700.0], false, false);
    shown.wait(RESTLESS);
    shown.report([130.0, 90.0], [1010.0, 710.0], false, false);
    shown.wait(RESTLESS);
    assert_eq!(saved(dir.path()), Placement::default(), "not while it is still being moved");
    shown.wait(SETTLED);
    assert_eq!(kept(saved(dir.path())), (Some([130.0, 90.0]), [1010.0, 710.0], false));
}

#[test]
fn a_maximized_window_keeps_the_size_and_place_it_had_before() {
    let dir = fixture();
    let mut shown = Shown::new(dir.path());
    shown.report([120.0, 80.0], [1000.0, 700.0], false, false);
    shown.wait(SETTLED);
    shown.report([0.0, 0.0], [1920.0, 1040.0], true, false);
    shown.wait(SETTLED);
    let placement = saved(dir.path());
    assert_eq!(kept(placement), (Some([120.0, 80.0]), [1000.0, 700.0], true));
    let viewport = options(Start::Normal, placement).viewport;
    assert_eq!(viewport.inner_size, Some(vec2(1000.0, 700.0)));
    assert_eq!(viewport.position, Some(pos2(120.0, 80.0)));
    assert_eq!(viewport.maximized, Some(true));
}

#[test]
fn a_minimized_window_keeps_the_place_it_had() {
    let dir = fixture();
    let mut shown = Shown::new(dir.path());
    shown.report([120.0, 80.0], [1000.0, 700.0], false, false);
    shown.wait(SETTLED);
    shown.report([-32_000.0, -32_000.0], [160.0, 28.0], false, true);
    shown.wait(SETTLED);
    assert_eq!(kept(saved(dir.path())), (Some([120.0, 80.0]), [1000.0, 700.0], false));
}

#[test]
fn a_window_closed_while_it_still_moves_keeps_its_last_place() {
    let dir = fixture();
    let mut shown = Shown::new(dir.path());
    shown.report([120.0, 80.0], [1000.0, 700.0], false, false);
    eframe::App::on_exit(shown.harness.state_mut());
    assert_eq!(kept(saved(dir.path())), (Some([120.0, 80.0]), [1000.0, 700.0], false));
}

#[test]
fn closing_a_window_with_nothing_changed_writes_nothing() {
    let dir = fixture();
    let mut shown = Shown::new(dir.path());
    eframe::App::on_exit(shown.harness.state_mut());
    assert!(!dir.path().join("appdata").join("layout.toml").exists());
}

#[test]
fn a_window_hidden_in_the_tray_keeps_the_place_it_had_shown() {
    let dir = fixture();
    let mut shown = Shown::docked(dir.path(), Some(FakeTray::default()));
    shown.report([120.0, 80.0], [1000.0, 700.0], false, false);
    shown.wait(SETTLED);
    assert!(super::tray::hides(&super::tray::close(&mut shown.harness)));
    shown.report([-32_000.0, -32_000.0], [1000.0, 700.0], false, false);
    shown.wait(SETTLED);
    assert_eq!(kept(saved(dir.path())), (Some([120.0, 80.0]), [1000.0, 700.0], false));
}

#[test]
fn a_window_started_hidden_off_screen_keeps_the_place_saved() {
    let dir = fixture();
    let mut layout = Layout::default();
    layout.window_mut().follow([300.0, 200.0], [900.0, 500.0], true);
    layouts(dir.path()).save(&layout).expect("saves");
    let mut shown = Shown::started(dir.path(), None, Start::Hidden);
    shown.report([-32_000.0, -32_000.0], [900.0, 500.0], false, false);
    shown.wait(SETTLED);
    assert_eq!(saved(dir.path()), layout.window());
}

#[test]
fn a_window_never_moved_opens_where_windows_puts_it_and_a_hidden_one_off_screen() {
    let normal = options(Start::Normal, Placement::default()).viewport;
    assert_eq!(normal.inner_size, Some(vec2(960.0, 600.0)));
    assert_eq!(normal.position, None);
    assert_eq!(normal.maximized, Some(false));
    let mut moved = Placement::default();
    moved.follow([120.0, 80.0], [1000.0, 700.0], true);
    let hidden = options(Start::Hidden, moved).viewport;
    assert_eq!(hidden.position, Some(pos2(-32_000.0, -32_000.0)));
    assert_eq!(hidden.maximized, Some(false), "a hidden window stays its own size");
}

#[test]
fn the_sort_order_is_kept_between_sessions() {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut first = super::open(dir.path());
    for header in ["Size", "Size, sorted ascending"] {
        first.get_by_role_and_label(Role::ColumnHeader, header).click();
        settle(&mut first);
    }
    drop(first);
    let again = super::open(dir.path());
    assert!(again.query_by_role_and_label(Role::ColumnHeader, "Size, sorted descending").is_some());
}

#[test]
fn a_window_restored_beyond_every_monitor_is_brought_back_on_screen() {
    let cases = [
        (HiddenWindow::at(-32_000, -32_000), Start::Normal, true),
        (HiddenWindow::at(0, 0), Start::Normal, false),
        (HiddenWindow::at(-32_000, -32_000), Start::Hidden, false),
    ];
    for (window, start, moved) in cases {
        let context = Context::default();
        let mut output =
            context.run_ui(RawInput::default(), |ui| keep_on_screen(&window, ui.ctx(), start));
        output.textures_delta.clear();
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        let back = ViewportCommand::OuterPosition(pos2(64.0, 64.0));
        assert_eq!(commands.contains(&back), moved, "{start:?}");
    }
}

#[test]
fn the_window_opens_as_saved_or_as_by_default_when_the_layout_does_not_load() {
    let dir = fixture();
    let mut layout = Layout::default();
    layout.window_mut().follow([120.0, 80.0], [1000.0, 700.0], true);
    layouts(dir.path()).save(&layout).expect("saves");
    assert_eq!(Layouts::load(layouts(dir.path())).window(), layout.window());
    write_file(&dir.path().join("appdata").join("layout.toml"), b"columns = 1");
    assert_eq!(Layouts::load(layouts(dir.path())).window(), Placement::default());
}
