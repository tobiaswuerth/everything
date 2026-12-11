use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::{
    self, Align, Align2, Checkbox, Context, DragValue, Grid, Layout as Flow, RichText, ScrollArea,
    TextEdit, Ui, Vec2, vec2,
};

use super::status::clipped;
use super::theme;
use crate::app::controller::Controller;
use crate::domain::settings::{RESCAN_MINUTES, Settings, SettingsDraft, Theme};
use crate::system::store::StoreError;

const DIALOG_WIDTH: f32 = 540.0;
const FIELD_HEIGHT: f32 = 110.0;
const FIELD_WIDTH: f32 = 380.0;
const GRID_SPACING: Vec2 = vec2(14.0, 8.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DraftAction {
    Cancel,
    Save,
}

#[derive(Debug)]
pub(super) struct Draft {
    error: Option<String>,
    settings: SettingsDraft,
}

impl Draft {
    pub(super) fn new(settings: &Settings) -> Self {
        Self { error: None, settings: SettingsDraft::new(settings) }
    }
}

fn buttons(ui: &mut Ui, action: &mut Option<DraftAction>) {
    let right = Flow::right_to_left(Align::Center);
    drop(ui.horizontal(|row| {
        drop(row.with_layout(right, |buttons| {
            if buttons.add(theme::primary(buttons, "Save")).clicked() {
                *action = Some(DraftAction::Save);
            }
            if buttons.button("Cancel").clicked() {
                *action = Some(DraftAction::Cancel);
            }
        }));
    }));
}

fn field(grid: &mut Ui, label: &str, hint: &str, text: &mut String) {
    let label_id = grid.label(label).id;
    let _: ScrollAreaOutput<()> =
        ScrollArea::vertical().id_salt(label).max_height(FIELD_HEIGHT).show(grid, |area| {
            let edit = TextEdit::multiline(text)
                .hint_text(hint)
                .desired_rows(3)
                .desired_width(FIELD_WIDTH);
            drop(area.add(edit).labelled_by(label_id));
        });
    grid.end_row();
}

// Rescans run only where live updates cannot follow a folder, so while they follow every folder
// the setting is shown but cannot be changed.
fn rescan_row(grid: &mut Ui, settings: &mut SettingsDraft, live: bool) {
    let label = grid.label("Rescan").id;
    drop(grid.horizontal(|row| {
        drop(row.add_enabled(!live, Checkbox::new(settings.rescan_mut(), "every")));
        let enabled = !live && *settings.rescan_mut();
        let minutes = DragValue::new(settings.rescan_minutes_mut()).range(RESCAN_MINUTES);
        drop(row.add_enabled(enabled, minutes).labelled_by(label));
        let note = if live {
            "minutes, not needed: live updates follow every folder"
        } else {
            "minutes where live updates are unavailable"
        };
        drop(row.label(note));
    }));
    grid.end_row();
}

fn heading(ui: &mut Ui, title: &str) {
    drop(ui.label(RichText::new(title).strong()));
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

pub(super) fn show(context: &Context, draft: &mut Draft, controller: &mut Controller) -> bool {
    let live = controller.indexer().follows_everything();
    let mut action = None;
    let window = egui::Window::new("Settings")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(DIALOG_WIDTH);
    drop(window.show(context, |ui| {
        heading(ui, "Indexing");
        drop(Grid::new("settings-indexing").num_columns(2).spacing(GRID_SPACING).show(
            ui,
            |grid| {
                let roots = "One folder per line. Leave empty to index every drive.";
                field(grid, "Folders to index", roots, draft.settings.roots_mut());
                let names = "One glob per line, such as .venv or *.tmp";
                field(grid, "Excluded names", names, draft.settings.exclude_names_mut());
                let paths = "One glob per line, such as C:\\Windows";
                field(grid, "Excluded paths", paths, draft.settings.exclude_paths_mut());
                rescan_row(grid, &mut draft.settings, live);
            },
        ));
        heading(ui, "Appearance");
        drop(ui.horizontal(|row| theme_choice(row, draft.settings.theme_mut())));
        let strip = "Show a map of the sorted column beside the list's scroll bar";
        drop(ui.checkbox(draft.settings.scroll_map_mut(), strip));
        heading(ui, "Window");
        let tray = "Keep running in the tray when the window is closed";
        drop(ui.checkbox(draft.settings.close_to_tray_mut(), tray));
        if let Some(error) = draft.error.as_deref() {
            drop(ui.colored_label(ui.visuals().error_fg_color, clipped(error)));
        }
        drop(ui.separator());
        buttons(ui, &mut action);
    }));
    match action {
        Some(DraftAction::Save) => save(controller, draft),
        Some(DraftAction::Cancel) => true,
        None => false,
    }
}

fn theme_choice(ui: &mut Ui, theme: &mut Theme) {
    drop(ui.label("Theme"));
    drop(ui.radio_value(theme, Theme::Light, "Light"));
    drop(ui.radio_value(theme, Theme::Dark, "Dark"));
}
