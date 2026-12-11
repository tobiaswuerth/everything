use eframe::egui::accesskit::Role;
use eframe::egui::{
    Align2, Atom, Button, Color32, IdSalt, InnerResponse, Popup, Response, Ui, WidgetInfo, vec2,
};

use super::theme;
use crate::app::controller::Controller;

const DOT_RADIUS: f32 = 4.0;
const DOT_SIDE: f32 = 8.0;
const INDEXING: &str = "Indexing\u{2026}";
const LIVE: &str = "Live";
const LIVE_TIP: &str =
    "Changes on disk show up as they happen.\nClick or right-click to scan everything again.";

// How the index keeps up with the disk, at the top bar. With live updates on every indexed folder
// that is "Live", with a green dot, whose menu rescans, or "Indexing…" while a scan runs;
// otherwise the Rescan button, which waits while a scan runs.
pub(super) fn show(ui: &mut Ui, controller: &mut Controller) {
    let scanning = controller.indexer().scanned().is_some();
    if !controller.indexer().follows_everything() {
        if ui.add_enabled(!scanning, Button::new("Rescan")).clicked() {
            controller.rescan();
        }
        return;
    }
    if scanning {
        drop(pill(ui, INDEXING, ui.visuals().hyperlink_color));
        return;
    }
    let response = pill(ui, LIVE, theme::good(ui)).on_hover_text(LIVE_TIP);
    let menu = |inside: &mut Ui| inside.button("Rescan now").clicked();
    let chosen = |shown: Option<InnerResponse<bool>>| shown.is_some_and(|popup| popup.inner);
    let clicked = Popup::menu(&response).id(response.id.with("menu")).show(menu);
    if chosen(clicked) || chosen(Popup::context_menu(&response).show(menu)) {
        controller.rescan();
    }
}

// A button-like field with a dot of the colour given before its text, which reads as a status.
fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    // The space before the text, where the dot goes.
    let marker = Atom::custom(IdSalt::new("status dot"), vec2(DOT_SIDE, DOT_SIDE));
    let response = ui.add(Button::new((marker, text)).frame_when_inactive(true));
    let inside = response.rect.shrink2(ui.spacing().button_padding);
    let center =
        Align2::LEFT_CENTER.align_size_within_rect(vec2(DOT_SIDE, DOT_SIDE), inside).center();
    let _dot = ui.painter().circle_filled(center, DOT_RADIUS, color);
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    response
}
