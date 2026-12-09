use core::time::Duration;

use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    self, Align, CentralPanel, Context, Layout, Panel, ScrollArea, TextEdit, Ui, ViewportCommand,
};
use egui_extras::{Column as Width, TableBuilder, TableRow};

use super::cli::Start;
use super::controller::{Controller, ThreadSpawner};
use super::format::{Formatter, count, size};
use crate::domain::index::MAX_NAME_BYTES;
use crate::domain::order::{Column, Direction};
use crate::domain::settings::{SettingsDraft, Theme};
use crate::system::store::{SettingsStore, StoreError};

#[cfg(test)]
mod tests;

const APP_NAME: &str = "everything";
const FIELD_HEIGHT: f32 = 110.0;
const HEADER_HEIGHT: f32 = 22.0;
const MAX_LISTED_UNREADABLE: usize = 20;
const MAX_MESSAGE_CHARS: usize = 300;
const OFF_SCREEN: [f32; 2] = [-32_000.0, -32_000.0];
const ROW_HEIGHT: f32 = 18.0;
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
    draft: Option<Draft>,
    formatter: Formatter,
    query: String,
    startup: Startup,
}

impl EverythingApp {
    pub(crate) const fn new(controller: Controller, formatter: Formatter, start: Start) -> Self {
        let startup = match start {
            Start::Minimized => Startup::FirstFrame,
            Start::Hidden | Start::Normal => Startup::Shown,
        };
        Self { controller, draft: None, formatter, query: String::new(), startup }
    }

    fn results_table(&mut self, ui: &mut Ui) {
        let (sorted_by, direction) = self.controller.results().sort();
        let mut clicked = None;
        let results = self.controller.results();
        let index = results.catalog().index();
        let rows = results.rows();
        let formatter = &self.formatter;
        let _: ScrollAreaOutput<()> = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Width::initial(260.0).at_least(60.0))
            .column(Width::initial(380.0).at_least(60.0))
            .column(Width::initial(100.0).at_least(40.0))
            .column(Width::remainder().at_least(120.0))
            .header(HEADER_HEIGHT, |mut header| {
                clicked = header_row(&mut header, sorted_by, direction);
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                    let Some(&id) = rows.get(row.index()) else { return };
                    let meta = index.meta(id);
                    text_cell(&mut row, index.name(id));
                    text_cell(&mut row, &index.folder(id));
                    text_cell(&mut row, &size(meta));
                    text_cell(&mut row, &formatter.modified(meta));
                });
            });
        if let Some(column) = clicked {
            self.controller.results_mut().sort_by(column);
        }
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
        drop(CentralPanel::default().show(ui, |central| self.results_table(central)));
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

fn header_row(
    header: &mut TableRow<'_, '_>,
    sorted_by: Column,
    direction: Direction,
) -> Option<Column> {
    let mut clicked = None;
    for column in Column::ALL {
        drop(header.col(|cell| {
            if cell.button(header_label(column, sorted_by, direction)).clicked() {
                clicked = Some(column);
            }
        }));
    }
    clicked
}

fn header_label(column: Column, sorted_by: Column, direction: Direction) -> String {
    let mark = match direction {
        _ if column != sorted_by => "",
        Direction::Ascending => " ^",
        Direction::Descending => " v",
    };
    format!("{}{mark}", column.label())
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

pub(crate) fn launch(store: SettingsStore, start: Start) -> eframe::Result {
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
            Ok(Box::new(EverythingApp::new(controller, Formatter::system(), start)))
        }),
    )
}

fn theme_choice(ui: &mut Ui, theme: &mut Theme) {
    drop(ui.label("Theme"));
    drop(ui.radio_value(theme, Theme::Light, "Light"));
    drop(ui.radio_value(theme, Theme::Dark, "Dark"));
}

fn text_cell(row: &mut TableRow<'_, '_>, text: &str) {
    drop(row.col(|cell| {
        drop(cell.label(text));
    }));
}
