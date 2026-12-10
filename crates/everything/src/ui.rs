mod dock;
mod format;
mod scrubber;
mod settings;
mod table;
mod theme;

use alloc::sync::Arc;
use std::path::Path;

use eframe::egui::{
    self, Button, CentralPanel, Context, Panel, Popup, TextEdit, Ui, ViewportCommand, Visuals,
};
use everything_icon::drawing;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::app::clock::{Clock, MonotonicClock};
use crate::app::controller::Controller;
use crate::app::indexer::{BUSY_POLL, Indexer};
use crate::app::jobs::ThreadSpawner;
use crate::app::notes::Notes;
use crate::domain::index::{EntryId, NAMES_BUDGET};
use crate::domain::layout::Layout;
use crate::domain::settings::Theme;
use crate::domain::snapshot::Snapshot;
use crate::system::cache::IndexCache;
use crate::system::desktop::{Desktop, Explorer};
use crate::system::fonts;
use crate::system::instance::{Instance, Listener, Summons};
use crate::system::store::{LayoutStore, SettingsStore};
use crate::system::tray::{SystemTray, Tray};
use crate::system::wake::Wake;
use crate::system::watch::NotifyWatcher;
use crate::system::win32;
use dock::Dock;
use format::{Formatter, count};
use settings::Draft;
use table::RowAction;

#[cfg(test)]
mod tests;

const APP_NAME: &str = "everything";
const LINE_BREAK: &str = "\r\n";
const MAX_LISTED_UNREADABLE: usize = 20;
const MAX_MESSAGE_CHARS: usize = 300;
const OFF_SCREEN: [f32; 2] = [-32_000.0, -32_000.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Hidden,
    Minimized,
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Startup {
    FirstFrame,
    Minimize,
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Concern {
    Fonts,
    Layout,
    Shell,
    Tray,
}

pub(crate) struct Platform {
    clock: Arc<dyn Clock>,
    desktop: Box<dyn Desktop>,
    summons: Box<dyn Summons>,
    tray: Option<Box<dyn Tray>>,
}

#[derive(Debug)]
pub(crate) struct EverythingApp {
    clock: Arc<dyn Clock>,
    controller: Controller,
    desktop: Box<dyn Desktop>,
    dock: Dock,
    draft: Option<Draft>,
    formatter: Formatter,
    layout: Layout,
    layout_store: LayoutStore,
    notes: Notes<Concern>,
    query: String,
    saved_layout: Layout,
    startup: Startup,
    styled: bool,
    summons: Box<dyn Summons>,
}

impl EverythingApp {
    pub(crate) fn new(
        controller: Controller,
        layout_store: LayoutStore,
        formatter: Formatter,
        start: Start,
        platform: Platform,
    ) -> Self {
        let startup = match start {
            Start::Minimized => Startup::FirstFrame,
            Start::Hidden | Start::Normal => Startup::Shown,
        };
        let mut notes = Notes::default();
        let layout = layout_store.load().unwrap_or_else(|error| {
            notes.put(Concern::Layout, error.to_string());
            Layout::default()
        });
        Self {
            clock: platform.clock,
            controller,
            desktop: platform.desktop,
            dock: Dock::new(platform.tray, start != Start::Hidden),
            draft: None,
            formatter,
            saved_layout: layout.clone(),
            layout,
            layout_store,
            notes,
            query: String::new(),
            startup,
            styled: false,
            summons: platform.summons,
        }
    }

    fn perform(&mut self, context: &Context, action: RowAction) {
        let (snapshot, rows, selection) = self.controller.results_mut().view();
        let lines = |part: fn(&Snapshot, EntryId) -> String| {
            let selected = selection.ordered(rows);
            selected.into_iter().map(|id| part(snapshot, id)).collect::<Vec<_>>().join(LINE_BREAK)
        };
        let started = match action {
            RowAction::CopyNames => {
                context.copy_text(lines(|entries, id| entries.name(id).to_owned()));
                None
            }
            RowAction::CopyPaths => {
                context.copy_text(lines(Snapshot::path));
                None
            }
            RowAction::Open(id) => Some(self.desktop.open(Path::new(&snapshot.path(id)))),
            RowAction::Reveal(id) => Some(self.desktop.reveal(Path::new(&snapshot.path(id)))),
        };
        if let Some(outcome) = started {
            let problem = outcome.err().map(|error| format!("could not start Explorer: {error}"));
            self.notes.set(Concern::Shell, problem);
        }
    }

    fn persist_layout(&mut self, context: &Context) {
        if self.layout == self.saved_layout || context.input(|input| input.pointer.any_down()) {
            return;
        }
        let problem = self.layout_store.save(&self.layout).err().map(|error| error.to_string());
        self.notes.set(Concern::Layout, problem);
        self.saved_layout = self.layout.clone();
    }

    fn search_bar(&mut self, ui: &mut Ui) {
        if ui.button("Settings").clicked() {
            let settings = self.controller.settings();
            let _open: &mut Draft = self.draft.get_or_insert_with(|| Draft::new(settings));
        }
        let idle = self.controller.indexer().scanned().is_none();
        if ui.add_enabled(idle, Button::new("Rescan")).clicked() {
            self.controller.rescan();
        }
        let response = ui.add(
            TextEdit::singleline(&mut self.query).hint_text("Search").desired_width(f32::INFINITY),
        );
        if self.draft.is_none() && ui.memory(|memory| memory.focused().is_none()) {
            response.request_focus();
        }
        if response.changed() {
            self.controller.results_mut().set_query(&self.query);
        }
    }

    fn settings_window(&mut self, context: &Context) {
        if let Some(draft) = self.draft.as_mut()
            && settings::show(context, draft, &mut self.controller)
        {
            self.draft = None;
        }
    }

    fn status_bar(&self, ui: &mut Ui) {
        let results = self.controller.results();
        let shown = format!("{} objects", count(results.rows().len()));
        let mut parts = match (self.controller.indexer().scanned(), results.generation()) {
            (None, _) => vec![shown],
            (Some(entries), 0) => {
                vec![format!("Indexing\u{2026} {} entries so far", count(entries))]
            }
            (Some(entries), _) => {
                vec![shown, format!("updating the index\u{2026} {} entries so far", count(entries))]
            }
        };
        let unreadable = self.controller.unreadable();
        if !unreadable.is_empty() {
            parts.push(format!("{} not readable", count(unreadable.len())));
        }
        parts.extend(self.controller.notes().map(clipped));
        parts.extend(self.notes.lines().map(clipped));
        let listed: Vec<&str> =
            unreadable.iter().take(MAX_LISTED_UNREADABLE).map(String::as_str).collect();
        let label = ui.label(parts.join(" | "));
        if !listed.is_empty() {
            drop(label.on_hover_text(listed.join("\n")));
        }
    }

    fn with_problems(mut self, fonts: Option<String>, tray: Option<String>) -> Self {
        self.notes.set(Concern::Fonts, fonts);
        self.notes.set(Concern::Tray, tray);
        self
    }
}

impl eframe::App for EverythingApp {
    // eframe's near-black would show wherever a frame does not cover the window, such as while it
    // is resized.
    fn clear_color(&self, visuals: &Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    // The time comes from the clock: eframe runs only this logic for a minimized or hidden
    // window, without a frame that would advance egui's own input time.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let close_to_tray = self.controller.settings().close_to_tray();
        if let Some(outcome) = self.dock.follow(ctx, close_to_tray) {
            self.notes.set(Concern::Tray, outcome.err());
        }
        if self.summons.asked() {
            self.dock.show(ctx);
        }
        let held = held(ctx, self.dock.hidden());
        let next = if held { Some(BUSY_POLL) } else { self.controller.poll(self.clock.now()) };
        if let Some(wait) = next {
            ctx.request_repaint_after(wait);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.startup = match self.startup {
            Startup::Shown => Startup::Shown,
            Startup::FirstFrame => {
                ui.ctx().request_repaint();
                Startup::Minimize
            }
            Startup::Minimize => {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                Startup::Shown
            }
        };
        if !self.styled {
            theme::install(ui.ctx());
            self.styled = true;
        }
        theme::apply(ui.ctx(), self.controller.settings().theme());
        let bar = theme::bar(ui);
        drop(
            Panel::top("search")
                .frame(bar)
                .show(ui, |top| top.horizontal(|row| self.search_bar(row))),
        );
        drop(Panel::bottom("status").frame(bar).show(ui, |bottom| self.status_bar(bottom)));
        let (sort, action) = CentralPanel::default()
            .frame(theme::list(ui))
            .show(ui, |central| {
                table::show(
                    central,
                    self.controller.results_mut(),
                    &mut self.layout,
                    &self.formatter,
                )
            })
            .inner;
        if let Some(column) = sort {
            self.controller.results_mut().sort_by(column);
        }
        if let Some(chosen) = action {
            self.perform(&ui.ctx().clone(), chosen);
        }
        self.persist_layout(&ui.ctx().clone());
        self.settings_window(&ui.ctx().clone());
    }
}

fn boxed(tray: SystemTray) -> Box<dyn Tray> {
    Box::new(tray)
}

fn clipped(text: &str) -> String {
    let mut characters = text.chars();
    let mut shown: String = characters.by_ref().take(MAX_MESSAGE_CHARS).collect();
    if characters.next().is_some() {
        shown.push('\u{2026}');
    }
    shown
}

// eframe creates the window hidden and shows it after the first frame: its title bar takes the
// app's theme before that instead of fading over from the system's.
fn title_bar(window: &dyn HasWindowHandle, theme: Theme) {
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|found| found.as_raw()) {
        win32::dark_title_bar(handle.hwnd.get(), theme == Theme::Dark);
    }
}

fn placed(viewport: egui::ViewportBuilder, start: Start) -> egui::ViewportBuilder {
    match start {
        Start::Normal => viewport,
        Start::Minimized => viewport.with_active(false),
        Start::Hidden => viewport.with_active(false).with_taskbar(false).with_position(OFF_SCREEN),
    }
}

pub(crate) fn launch(dir: &Path, start: Start, instance: Option<Instance>) -> eframe::Result {
    let store = SettingsStore::in_dir(dir);
    let layout_store = LayoutStore::in_dir(dir);
    let cache = IndexCache::in_dir(dir);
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
    let options = eframe::NativeOptions { viewport, ..eframe::NativeOptions::default() };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |creation| {
            let (files, font_problem) = fonts::windows_fonts().into_parts();
            theme::install_fonts(&creation.egui_ctx, files);
            let wake = waker(creation.egui_ctx.clone());
            let tray = SystemTray::start(APP_NAME, drawing::rgba(), drawing::SIDE, &wake);
            let summons = Listener::start(instance, wake.clone())?;
            let tray_problem = tray.as_ref().err().cloned();
            let clock: Arc<dyn Clock> = Arc::new(MonotonicClock::new());
            let platform = Platform {
                clock: Arc::clone(&clock),
                desktop: Box::new(Explorer::new()),
                summons: Box::new(summons),
                tray: tray.ok().map(boxed),
            };
            let watcher = Box::new(NotifyWatcher::new(wake));
            let spawner = Box::new(ThreadSpawner::new()?);
            let indexer = Indexer::new(cache, spawner, watcher, clock, NAMES_BUDGET);
            let controller = Controller::new(store, indexer);
            title_bar(creation, controller.settings().theme());
            let formatter = Formatter::system();
            let app = EverythingApp::new(controller, layout_store, formatter, start, platform);
            Ok(Box::new(app.with_problems(font_problem, tray_problem)))
        }),
    )
}

// egui maps a press or release to the row that the frame before showed at that spot, so the list
// holds still while a button is down and in the frame it is released, and while a menu is open.
// A minimized or hidden window takes no clicks, its pointer state may be stale, and a menu left
// open in it would hold the list until the window is shown again.
fn held(ctx: &Context, hidden: bool) -> bool {
    if hidden || ctx.input(|input| input.viewport().minimized == Some(true)) {
        Popup::close_all(ctx);
        return false;
    }
    let pointing = ctx.input(|input| input.pointer.any_down() || input.pointer.any_released());
    pointing || Popup::is_any_open(ctx)
}

fn waker(ctx: Context) -> Wake {
    Wake::new(move || ctx.request_repaint())
}
