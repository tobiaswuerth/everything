use core::time::Duration;

use eframe::egui::accesskit::Role;
use eframe::egui::{
    Align2, Atom, Button, IdSalt, InnerResponse, Popup, Response, Stroke, Ui, WidgetInfo, vec2,
};

use super::theme;
use crate::app::controller::Controller;

#[cfg(test)]
mod tests;

// How long the ring around the dot shows after a live change arrived.
const BLINK: Duration = Duration::from_millis(1500);
const DOT_RADIUS: f32 = 4.0;
const DOT_SIDE: f32 = 8.0;
const INDEXING: &str = "Indexing\u{2026}";
const LIVE: &str = "Live";
const LIVE_TIP: &str =
    "Changes on disk show up as they happen.\nClick or right-click to scan everything again.";
const RING_RADIUS: f32 = 7.0;
const RING_WIDTH: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dot {
    Busy,
    Changed,
    Live,
}

// How the index keeps up with the disk, at the top bar. With live updates on every indexed folder
// that is "Live", whose dot rings for a moment when a change arrives and whose menu rescans, or
// "Indexing…" while a scan runs; otherwise the Rescan button, which waits while a scan runs.
#[derive(Debug, Default)]
pub(super) struct Indexing {
    changed: Option<Duration>,
    seen: Option<u64>,
}

impl Indexing {
    // How much longer the ring shows: a change of the listed generation after the first one seen
    // starts it again.
    fn ringing(&mut self, generation: u64, now: Duration) -> Option<Duration> {
        if self.seen.is_some_and(|seen| seen != generation) {
            self.changed = Some(now);
        }
        self.seen = Some(generation);
        let end = self.changed?.saturating_add(BLINK);
        end.checked_sub(now).filter(|left| !left.is_zero())
    }

    pub(super) fn show(&mut self, ui: &mut Ui, controller: &mut Controller, now: Duration) {
        let scanning = controller.indexer().scanned().is_some();
        if !controller.indexer().follows_everything() {
            if ui.add_enabled(!scanning, Button::new("Rescan")).clicked() {
                controller.rescan();
            }
            return;
        }
        if scanning {
            drop(pill(ui, INDEXING, Dot::Busy));
            return;
        }
        let ringing = self.ringing(controller.results().generation(), now);
        if let Some(left) = ringing {
            ui.ctx().request_repaint_after(left);
        }
        let dot = if ringing.is_some() { Dot::Changed } else { Dot::Live };
        let response = pill(ui, LIVE, dot).on_hover_text(LIVE_TIP);
        let menu = |inside: &mut Ui| inside.button("Rescan now").clicked();
        let chosen = |shown: Option<InnerResponse<bool>>| shown.is_some_and(|popup| popup.inner);
        let clicked = Popup::menu(&response).id(response.id.with("menu")).show(menu);
        if chosen(clicked) || chosen(Popup::context_menu(&response).show(menu)) {
            controller.rescan();
        }
    }
}

// A button-like field with a dot before its text, which reads as a status: a green dot, ringed
// after a change, or a blue one while busy.
fn pill(ui: &mut Ui, text: &str, dot: Dot) -> Response {
    let color = match dot {
        Dot::Busy => ui.visuals().hyperlink_color,
        Dot::Changed | Dot::Live => theme::good(ui),
    };
    // The space before the text, where the dot goes.
    let marker = Atom::custom(IdSalt::new("status dot"), vec2(DOT_SIDE, DOT_SIDE));
    let response = ui.add(Button::new((marker, text)).frame_when_inactive(true));
    let inside = response.rect.shrink2(ui.spacing().button_padding);
    let center =
        Align2::LEFT_CENTER.align_size_within_rect(vec2(DOT_SIDE, DOT_SIDE), inside).center();
    let _dot = ui.painter().circle_filled(center, DOT_RADIUS, color);
    if dot == Dot::Changed {
        let ring = Stroke::new(RING_WIDTH, color);
        let _ring = ui.painter().circle_stroke(center, RING_RADIUS, ring);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    response
}
