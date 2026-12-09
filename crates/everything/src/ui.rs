mod dock;
mod format;
mod icon;
mod settings;
mod table;
mod theme;

use alloc::sync::Arc;
use core::time::Duration;
use std::path::Path;

use eframe::egui::{
    self, Button, CentralPanel, Context, Panel, Popup, TextEdit, Ui, ViewportCommand,
};

use crate::app::controller::Controller;
use crate::app::indexer::{BUSY_POLL, Indexer};
use crate::app::jobs::ThreadSpawner;
use crate::domain::index::{EntryId, MAX_NAME_BYTES};
use crate::domain::layout::Layout;
use crate::domain::snapshot::Snapshot;
use crate::system::cache::IndexCache;
use crate::system::desktop::{Desktop, Explorer};
use crate::system::fonts;
use crate::system::store::{LayoutStore, SettingsStore};
use crate::system::tray::{SystemTray, Tray};
use crate::system::wake::Wake;
use crate::system::watch::NotifyWatcher;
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

pub(crate) struct Platform {
    desktop: Box<dyn Desktop>,
    tray: Option<Box<dyn Tray>>,
}

#[derive(Debug)]
pub(crate) struct EverythingApp {
    controller: Controller,
    desktop: Box<dyn Desktop>,
    dock: Dock,
    draft: Option<Draft>,
    formatter: Formatter,
    layout: Layout,
    layout_problem: Option<String>,
    layout_store: LayoutStore,
    notice: Option<String>,
    query: String,
    saved_layout: Layout,
    startup: Startup,
    styled: bool,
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
        let (layout, layout_problem) = match layout_store.load() {
            Ok(layout) => (layout, None),
            Err(error) => (Layout::default(), Some(error.to_string())),
        };
        Self {
            controller,
            desktop: platform.desktop,
            dock: Dock::new(platform.tray, start != Start::Hidden),
            draft: None,
            formatter,
            saved_layout: layout.clone(),
            layout,
            layout_problem,
            layout_store,
            notice: None,
            query: String::new(),
            startup,
            styled: false,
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
                Ok(())
            }
            RowAction::CopyPaths => {
                context.copy_text(lines(Snapshot::path));
                Ok(())
            }
            RowAction::Open(id) => self.desktop.open(Path::new(&snapshot.path(id))),
            RowAction::Reveal(id) => self.desktop.reveal(Path::new(&snapshot.path(id))),
        };
        if let Err(error) = started {
            self.notice = Some(format!("could not start Explorer: {error}"));
        }
    }

    fn persist_layout(&mut self, context: &Context) {
        if self.layout == self.saved_layout || context.input(|input| input.pointer.any_down()) {
            return;
        }
        self.layout_problem =
            self.layout_store.save(&self.layout).err().map(|error| error.to_string());
        self.saved_layout = self.layout.clone();
    }

    fn search_bar(&mut self, ui: &mut Ui) {
        if ui.button("Settings").clicked() {
            self.draft = Some(Draft::new(self.controller.settings()));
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
        parts.extend(self.controller.message().map(clipped));
        parts.extend(self.notice.as_deref().map(clipped));
        parts.extend(self.layout_problem.as_deref().map(clipped));
        let listed: Vec<&str> =
            unreadable.iter().take(MAX_LISTED_UNREADABLE).map(String::as_str).collect();
        let label = ui.label(parts.join(" | "));
        if !listed.is_empty() {
            drop(label.on_hover_text(listed.join("\n")));
        }
    }

    fn with_notice(mut self, notice: Option<String>) -> Self {
        self.notice = notice;
        self
    }
}

impl eframe::App for EverythingApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let now = Duration::try_from_secs_f64(ctx.input(|input| input.time)).unwrap_or_default();
        let held = Popup::is_any_open(ctx);
        let next = if held { Some(BUSY_POLL) } else { self.controller.poll(now) };
        if let Some(wait) = next {
            ctx.request_repaint_after(wait);
        }
        let close_to_tray = self.controller.settings().close_to_tray();
        if let Some(problem) = self.dock.follow(ctx, close_to_tray) {
            self.notice = Some(problem);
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

fn placed(viewport: egui::ViewportBuilder, start: Start) -> egui::ViewportBuilder {
    match start {
        Start::Normal => viewport,
        Start::Minimized => viewport.with_active(false),
        Start::Hidden => viewport.with_active(false).with_taskbar(false).with_position(OFF_SCREEN),
    }
}

pub(crate) fn launch(dir: &Path, start: Start) -> eframe::Result {
    let store = SettingsStore::in_dir(dir);
    let layout_store = LayoutStore::in_dir(dir);
    let cache = IndexCache::in_dir(dir);
    let viewport = placed(
        egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([960.0, 600.0])
            .with_icon(Arc::new(egui::IconData {
                rgba: icon::rgba(),
                width: icon::SIDE,
                height: icon::SIDE,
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
            let tray = SystemTray::start(APP_NAME, icon::rgba(), icon::SIDE, &wake);
            let tray_problem = tray.as_ref().err().cloned();
            let platform =
                Platform { desktop: Box::new(Explorer::new()), tray: tray.ok().map(boxed) };
            let watcher = Box::new(NotifyWatcher::new(wake));
            let indexer =
                Indexer::new(cache, Box::new(ThreadSpawner::new()?), watcher, MAX_NAME_BYTES);
            let controller = Controller::new(store, indexer);
            let formatter = Formatter::system();
            let app = EverythingApp::new(controller, layout_store, formatter, start, platform);
            Ok(Box::new(app.with_notice(font_problem.or(tray_problem))))
        }),
    )
}

fn waker(ctx: Context) -> Wake {
    Wake::new(move || ctx.request_repaint())
}
