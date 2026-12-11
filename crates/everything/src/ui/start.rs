use alloc::sync::Arc;
use std::path::Path;

use eframe::egui::{self, Context};
use eframe::egui_wgpu::wgpu::Backends;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use everything_icon::drawing;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::format::Formatter;
use super::{APP_NAME, EverythingApp, OFF_SCREEN, Platform, Start, theme};
use crate::app::clock::{Clock, MonotonicClock};
use crate::app::controller::Controller;
use crate::app::indexer::Indexer;
use crate::app::jobs::ThreadSpawner;
use crate::app::measure::Measurer;
use crate::app::removal::Removals;
use crate::domain::index::NAMES_BUDGET;
use crate::domain::settings::Theme;
use crate::system::cache::IndexCache;
use crate::system::desktop::Explorer;
use crate::system::fonts;
use crate::system::instance::{Instance, Listener};
use crate::system::remove::ShellRemover;
use crate::system::store::{LayoutStore, SettingsStore};
use crate::system::tray::{SystemTray, Tray};
use crate::system::wake::Wake;
use crate::system::watch::NotifyWatcher;
use crate::system::win32;

fn boxed(tray: SystemTray) -> Box<dyn Tray> {
    Box::new(tray)
}

pub(crate) fn launch(dir: &Path, start: Start, instance: Option<Instance>) -> eframe::Result {
    let store = SettingsStore::in_dir(dir);
    let layout_store = LayoutStore::in_dir(dir);
    let cache = IndexCache::in_dir(dir);
    eframe::run_native(
        APP_NAME,
        options(start),
        Box::new(move |creation| {
            let (files, font_problem) = fonts::windows_fonts().into_parts();
            theme::install_fonts(&creation.egui_ctx, files);
            let wake = waker(creation.egui_ctx.clone());
            let tray = SystemTray::start(APP_NAME, drawing::rgba(), drawing::SIDE, &wake);
            let summons = Listener::start(instance, wake.clone())?;
            let tray_problem = tray.as_ref().err().cloned();
            let clock: Arc<dyn Clock> = Arc::new(MonotonicClock::new());
            let spawner = ThreadSpawner::new()?;
            let platform = Platform {
                clock: Arc::clone(&clock),
                desktop: Box::new(Explorer::new()),
                measurer: Measurer::new(Box::new(spawner.clone())),
                removals: Removals::new(
                    Arc::new(ShellRemover),
                    Box::new(spawner.clone()),
                    wake.clone(),
                ),
                summons: Box::new(summons),
                tray: tray.ok().map(boxed),
            };
            let watcher = Box::new(NotifyWatcher::new(wake));
            let indexer = Indexer::new(cache, Box::new(spawner), watcher, clock, NAMES_BUDGET);
            let controller = Controller::new(store, indexer);
            title_bar(creation, controller.settings().theme());
            let formatter = Formatter::system();
            let app = EverythingApp::new(controller, layout_store, formatter, start, platform);
            Ok(Box::new(app.with_problems(font_problem, tray_problem)))
        }),
    )
}

// The window: titled, sized and with its icon, and placed for the start.
pub(super) fn options(start: Start) -> eframe::NativeOptions {
    let viewport = placed(
        egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([960.0, 600.0])
            .with_icon(Arc::new(egui::IconData {
                rgba: drawing::rgba(),
                width: drawing::SIDE,
                height: drawing::SIDE,
            })),
        start,
    );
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

fn placed(viewport: egui::ViewportBuilder, start: Start) -> egui::ViewportBuilder {
    match start {
        Start::Normal => viewport,
        Start::Minimized => viewport.with_active(false),
        Start::Hidden => viewport.with_active(false).with_taskbar(false).with_position(OFF_SCREEN),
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
