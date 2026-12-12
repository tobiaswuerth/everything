use eframe::egui::{self, ViewportCommand, ViewportId};
use eframe::egui_wgpu::WgpuSetup;
use eframe::egui_wgpu::wgpu::Backends;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::{EverythingApp, app, fixture, open_started, prepare, visible};
use crate::domain::placement::Placement;
use crate::test_support::InlineSpawner;
use crate::ui::Start;
use crate::ui::start::options;

// The commands of a start's first frames, the ones the harness ran when it was built included.
pub(super) fn first_frames(harness: &mut Harness<'_, EverythingApp>) -> Vec<ViewportCommand> {
    let mut commands = Vec::new();
    for _frame in 0..4_u8 {
        if let Some(root) = harness.output().viewport_output.get(&ViewportId::ROOT) {
            commands.extend(root.commands.iter().cloned());
        }
        harness.step();
    }
    commands
}

pub(super) fn startup_commands(start: Start) -> Vec<ViewportCommand> {
    let dir = fixture();
    prepare(dir.path(), &[&dir.path().join("data")]);
    let app = app(dir.path(), Box::new(InlineSpawner), start);
    let mut harness = Harness::builder().with_max_steps(0).build_eframe(move |_creation| app);
    first_frames(&mut harness)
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
    let viewport = |start| options(start, Placement::default()).viewport;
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
    let setup = options(Start::Normal, Placement::default()).wgpu_options.wgpu_setup;
    let WgpuSetup::CreateNew(created) = setup else { panic!("the window creates its own device") };
    assert_eq!(created.instance_descriptor.backends, Backends::DX12);
}
