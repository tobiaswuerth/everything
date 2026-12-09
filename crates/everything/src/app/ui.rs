mod table;

use core::time::Duration;
use std::path::Path;

use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::{self, CentralPanel, Context, Panel, ScrollArea, TextEdit, Ui, ViewportCommand};

use super::cli::Start;
use super::controller::{Controller, ThreadSpawner};
use super::format::{Formatter, count};
use super::selection::Selection;
use crate::domain::index::{EntryId, Index, MAX_NAME_BYTES};
use crate::domain::layout::Layout;
use crate::domain::settings::{SettingsDraft, Theme};
use crate::system::desktop::{Desktop, Explorer};
use crate::system::store::{LayoutStore, SettingsStore, StoreError};
use table::RowAction;

#[cfg(test)]
mod tests;

const APP_NAME: &str = "everything";
const LINE_BREAK: &str = "\r\n";
const FIELD_HEIGHT: f32 = 110.0;
const MAX_LISTED_UNREADABLE: usize = 20;
const MAX_MESSAGE_CHARS: usize = 300;
const OFF_SCREEN: [f32; 2] = [-32_000.0, -32_000.0];
const SCAN_REPAINT: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DraftAction {
    Cancel,
    Save,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Startup {
    FirstFrame,
    Minimize,
    Shown,
}

#[derive(Debug)]
struct Draft {
    error: Option<String>,
    settings: SettingsDraft,
}

#[derive(Debug)]
pub(crate) struct EverythingApp {
    controller: Controller,
    desktop: Box<dyn Desktop>,
    draft: Option<Draft>,
    formatter: Formatter,
    layout: Layout,
    layout_store: LayoutStore,
    notice: Option<String>,
    query: String,
    saved_layout: Layout,
    selection: Selection,
    startup: Startup,
}

impl EverythingApp {
    pub(crate) fn new(
        controller: Controller,
        layout_store: LayoutStore,
        formatter: Formatter,
        start: Start,
        desktop: Box<dyn Desktop>,
    ) -> Self {
        let startup = match start {
            Start::Minimized => Startup::FirstFrame,
            Start::Hidden | Start::Normal => Startup::Shown,
        };
        let (layout, notice) = match layout_store.load() {
            Ok(layout) => (layout, None),
            Err(error) => (Layout::default(), Some(error.to_string())),
        };
        Self {
            controller,
            desktop,
            draft: None,
            formatter,
            saved_layout: layout.clone(),
            layout,
            layout_store,
            notice,
            query: String::new(),
            selection: Selection::default(),
            startup,
        }
    }

    fn perform(&mut self, context: &Context, action: RowAction) {
        let results = self.controller.results();
        let index = results.catalog().index();
        let lines = |part: fn(&Index, EntryId) -> String| {
            let selected = self.selection.ordered(results.rows());
            selected.into_iter().map(|id| part(index, id)).collect::<Vec<_>>().join(LINE_BREAK)
        };
        let started = match action {
            RowAction::CopyNames => {
                context.copy_text(lines(|entries, id| entries.name(id).to_owned()));
                Ok(())
            }
            RowAction::CopyPaths => {
                context.copy_text(lines(Index::path));
                Ok(())
            }
            RowAction::Open(id) => self.desktop.open(Path::new(&index.path(id))),
            RowAction::Reveal(id) => self.desktop.reveal(Path::new(&index.path(id))),
        };
        if let Err(error) = started {
            self.notice = Some(format!("could not start Explorer: {error}"));
        }
    }

    fn persist_layout(&mut self, context: &Context) {
        if self.layout == self.saved_layout || context.input(|input| input.pointer.any_down()) {
            return;
        }
        self.notice = self.layout_store.save(&self.layout).err().map(|error| error.to_string());
        self.saved_layout = self.layout.clone();
    }

    fn search_bar(&mut self, ui: &mut Ui) {
        if ui.button("Settings").clicked() {
            self.draft = Some(Draft {
                error: None,
                settings: SettingsDraft::new(self.controller.settings()),
            });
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
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let mut action = None;
        drop(egui::Window::new("Settings").collapsible(false).show(context, |window| {
            edit_lines(
                window,
                "Folders to index (one per line, empty: all drives)",
                draft.settings.roots_mut(),
            );
            edit_lines(
                window,
                "Excluded names (globs such as .venv or *.tmp)",
                draft.settings.exclude_names_mut(),
            );
            edit_lines(
                window,
                "Excluded paths (globs such as C:\\Windows)",
                draft.settings.exclude_paths_mut(),
            );
            drop(window.horizontal(|row| theme_choice(row, draft.settings.theme_mut())));
            if let Some(error) = draft.error.as_deref() {
                drop(window.colored_label(window.visuals().error_fg_color, clipped(error)));
            }
            drop(window.horizontal(|buttons| {
                if buttons.button("Save").clicked() {
                    action = Some(DraftAction::Save);
                }
                if buttons.button("Cancel").clicked() {
                    action = Some(DraftAction::Cancel);
                }
            }));
        }));
        let close = match action {
            Some(DraftAction::Save) => save(&mut self.controller, draft),
            Some(DraftAction::Cancel) => true,
            None => false,
        };
        if close {
            self.draft = None;
        }
    }

    fn status_bar(&self, ui: &mut Ui) {
        let mut parts = vec![self.controller.scanned().map_or_else(
            || format!("{} objects", count(self.controller.results().rows().len())),
            |entries| format!("Indexing\u{2026} {} entries so far", count(entries)),
        )];
        let unreadable = self.controller.unreadable();
        if !unreadable.is_empty() {
            parts.push(format!("{} not readable", count(unreadable.len())));
        }
        parts.extend(self.controller.message().map(clipped));
        parts.extend(self.notice.as_deref().map(clipped));
        let listed: Vec<&str> =
            unreadable.iter().take(MAX_LISTED_UNREADABLE).map(String::as_str).collect();
        let label = ui.label(parts.join(" | "));
        if !listed.is_empty() {
            drop(label.on_hover_text(listed.join("\n")));
        }
    }
}

impl eframe::App for EverythingApp {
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
        self.controller.poll();
        apply_theme(ui.ctx(), self.controller.settings().theme());
        if self.controller.scanned().is_some() {
            ui.ctx().request_repaint_after(SCAN_REPAINT);
        }
        drop(Panel::top("search").show(ui, |top| top.horizontal(|row| self.search_bar(row))));
        drop(Panel::bottom("status").show(ui, |bottom| self.status_bar(bottom)));
        self.selection.sync(self.controller.results().generation());
        let (sort, action) = CentralPanel::default()
            .show(ui, |central| {
                table::show(
                    central,
                    self.controller.results(),
                    &mut self.layout,
                    &self.formatter,
                    &mut self.selection,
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

fn apply_theme(context: &Context, theme: Theme) {
    let wanted = match theme {
        Theme::Dark => egui::Theme::Dark,
        Theme::Light => egui::Theme::Light,
    };
    if context.theme() != wanted {
        context.set_theme(wanted);
    }
}

fn clipped(text: &str) -> String {
    let mut characters = text.chars();
    let mut shown: String = characters.by_ref().take(MAX_MESSAGE_CHARS).collect();
    if characters.next().is_some() {
        shown.push('\u{2026}');
    }
    shown
}

fn edit_lines(ui: &mut Ui, label: &str, text: &mut String) {
    let label_id = ui.label(label).id;
    let _: ScrollAreaOutput<()> =
        ScrollArea::vertical().id_salt(label).max_height(FIELD_HEIGHT).show(ui, |field| {
            drop(
                field
                    .add(TextEdit::multiline(text).desired_rows(3).desired_width(f32::INFINITY))
                    .labelled_by(label_id),
            );
        });
}

fn placed(viewport: egui::ViewportBuilder, start: Start) -> egui::ViewportBuilder {
    match start {
        Start::Normal => viewport,
        Start::Minimized => viewport.with_active(false),
        Start::Hidden => viewport.with_active(false).with_taskbar(false).with_position(OFF_SCREEN),
    }
}

fn save(controller: &mut Controller, draft: &mut Draft) -> bool {
    draft.error = match draft.settings.parse() {
        Err(error) => Some(error.to_string()),
        Ok(settings) => match controller.apply_settings(settings) {
            Ok(()) => None,
            Err(error @ StoreError::Changed { current: _, path: _ }) => {
                draft.settings = SettingsDraft::new(controller.settings());
                Some(format!("{error}; the fields now show its current contents"))
            }
            Err(error) => Some(error.to_string()),
        },
    };
    draft.error.is_none()
}

pub(crate) fn launch(dir: &Path, start: Start) -> eframe::Result {
    let store = SettingsStore::in_dir(dir);
    let layout_store = LayoutStore::in_dir(dir);
    let viewport = placed(
        egui::ViewportBuilder::default().with_title(APP_NAME).with_inner_size([960.0, 600.0]),
        start,
    );
    let options = eframe::NativeOptions { viewport, ..eframe::NativeOptions::default() };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |_creation| {
            let controller = Controller::new(store, Box::new(ThreadSpawner), MAX_NAME_BYTES);
            let desktop = Box::new(Explorer::new());
            let formatter = Formatter::system();
            Ok(Box::new(EverythingApp::new(controller, layout_store, formatter, start, desktop)))
        }),
    )
}

fn theme_choice(ui: &mut Ui, theme: &mut Theme) {
    drop(ui.label("Theme"));
    drop(ui.radio_value(theme, Theme::Light, "Light"));
    drop(ui.radio_value(theme, Theme::Dark, "Dark"));
}
