use alloc::sync::Arc;
use core::fmt;
use std::path::Path;

use eframe::egui::{self, Context, ViewportCommand, pos2};
use eframe::egui_wgpu::wgpu::Backends;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use everything_icon::drawing;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::format::Formatter;
use super::{APP_NAME, EverythingApp, Layouts, OFF_SCREEN, Platform, Start, theme};
use crate::app::clock::{Clock, MonotonicClock};
use crate::app::controller::Controller;
use crate::app::indexer::Indexer;
use crate::app::jobs::ThreadSpawner;
use crate::app::measure::Measurer;
use crate::app::removal::Removals;
use crate::domain::index::NAMES_BUDGET;
use crate::domain::placement::Placement;
use crate::domain::settings::Theme;
use crate::system::autostart::RunKey;
use crate::system::cache::IndexCache;
use crate::system::desktop::Explorer;
use crate::system::fonts;
use crate::system::instance::{Instance, Listener};
use crate::system::remove::ShellRemover;
use crate::system::scan::DiskScanner;
use crate::system::store::{LayoutStore, SettingsStore};
use crate::system::tray::{NOTIFICATION_AREA, Shell, SystemTray, Tray};
use crate::system::wake::Wake;
use crate::system::watch::NotifyWatcher;
use crate::system::win32;

// Where a window lost beyond every monitor comes back, in points from the main monitor's corner.
const COMEBACK: [f32; 2] = [64.0, 64.0];

// The tray icon of a start that may go to the tray, or what kept it from being made; a hidden start
// adds none.
pub(super) fn tray<I, E>(
    start: Start,
    shell: Shell<I, E>,
    wake: &Wake,
) -> (Option<Box<dyn Tray>>, Option<String>)
where
    I: 'static,
    E: fmt::Display + 'static,
{
    if !start.docks() {
        return (None, None);
    }
    match SystemTray::start(shell, APP_NAME, drawing::rgba(), drawing::SIDE, wake) {
        Ok(made) => (Some(Box::new(made)), None),
        Err(problem) => (None, Some(problem)),
    }
}

pub(crate) fn launch(dir: &Path, start: Start, instance: Option<Instance>) -> eframe::Result {
    let store = SettingsStore::in_dir(dir);
    let layouts = Layouts::load(LayoutStore::in_dir(dir));
    let cache = IndexCache::in_dir(dir);
    eframe::run_native(
        APP_NAME,
        options(start, layouts.window()),
        Box::new(move |creation| {
            keep_on_screen(creation, &creation.egui_ctx, start);
            let (files, font_problem) = fonts::windows_fonts().into_parts();
            theme::install_fonts(&creation.egui_ctx, files);
            let wake = waker(creation.egui_ctx.clone());
            let (docked, tray_problem) = tray(start, NOTIFICATION_AREA, &wake);
            let summons = Listener::start(instance, wake.clone())?;
            let clock: Arc<dyn Clock> = Arc::new(MonotonicClock::new());
            let spawner = ThreadSpawner::new()?;
            let platform = Platform {
                autostart: Box::new(RunKey::current_user()),
                clock: Arc::clone(&clock),
                desktop: Box::new(Explorer::new()),
                measurer: Measurer::new(Box::new(spawner.clone()), wake.clone()),
                removals: Removals::new(
                    Arc::new(ShellRemover),
                    Box::new(spawner.clone()),
                    wake.clone(),
                ),
                summons: Box::new(summons),
                tray: docked,
            };
            let watcher = Box::new(NotifyWatcher::new(wake));
            let scanner = Arc::new(DiskScanner);
            let indexer =
                Indexer::new((cache, scanner), Box::new(spawner), watcher, clock, NAMES_BUDGET);
            let controller = Controller::new(store, indexer);
            title_bar(creation, controller.settings().theme());
            let formatter = Formatter::system();
            let app = EverythingApp::new(controller, layouts, formatter, start, platform);
            Ok(Box::new(app.with_problems(font_problem, tray_problem)))
        }),
    )
}

// The window: titled, with its icon, sized and placed as it was left, and placed for the start.
pub(super) fn options(start: Start, placement: Placement) -> eframe::NativeOptions {
    let titled = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size(placement.size())
        .with_icon(Arc::new(egui::IconData {
            rgba: drawing::rgba(),
            width: drawing::SIDE,
            height: drawing::SIDE,
        }));
    let viewport = placed(titled, start, placement);
    eframe::NativeOptions { viewport, wgpu_options: renderer(), ..eframe::NativeOptions::default() }
}

// Direct3D 12 draws the window on every Windows machine, through Windows' own software renderer
// (WARP) where no graphics card offers it. Left to choose, wgpu may take Vulkan or OpenGL, whose
// drivers for integrated graphics made the whole window flash.
fn renderer() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = Backends::DX12;
    WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..WgpuConfiguration::default() }
}

fn placed(
    viewport: egui::ViewportBuilder,
    start: Start,
    placement: Placement,
) -> egui::ViewportBuilder {
    match start {
        Start::Normal => restored(viewport, placement),
        Start::Background | Start::Minimized => restored(viewport, placement).with_active(false),
        Start::Hidden => viewport
            .with_active(false)
            .with_taskbar(false)
            .with_position(OFF_SCREEN)
            .with_maximized(false),
    }
}

// Where the window was left, maximized or not; one never moved goes where Windows puts it.
fn restored(viewport: egui::ViewportBuilder, placement: Placement) -> egui::ViewportBuilder {
    let placed = match placement.corner() {
        Some(corner) => viewport.with_position(corner),
        None => viewport,
    };
    placed.with_maximized(placement.maximized())
}

// A window shown at the place it was left, where no monitor is any more, comes back near the top
// left of the main one. A hidden start stays off screen on purpose.
pub(super) fn keep_on_screen(window: &dyn HasWindowHandle, context: &Context, start: Start) {
    let handle = window.window_handle().map(|found| found.as_raw());
    let lost = matches!(handle, Ok(RawWindowHandle::Win32(found)) if !win32::on_a_monitor(found.hwnd.get()));
    if lost && start != Start::Hidden {
        context.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(COMEBACK[0], COMEBACK[1])));
    }
}

// eframe creates the window hidden and shows it after the first frame: its title bar takes the
// app's theme before that instead of fading over from the system's.
pub(super) fn title_bar(window: &dyn HasWindowHandle, theme: Theme) {
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|found| found.as_raw()) {
        win32::dark_title_bar(handle.hwnd.get(), theme == Theme::Dark);
    }
}

pub(super) fn waker(ctx: Context) -> Wake {
    Wake::new(move || ctx.request_repaint())
}
