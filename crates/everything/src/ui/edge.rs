// The left edge of a panel on the right, which a drag moves to set the panel's width. The panel is
// shown as wide as the layout keeps it, but no wider than its room, and only a drag on its edge
// changes the width kept: a window narrowed for a moment leaves it as chosen.

use eframe::egui::emath::Rangef;
use eframe::egui::{CursorIcon, Rect, Response, Sense, Ui, vec2};

// How far into the panel a press takes its edge: within the panel's margin, clear of what it shows.
const GRIP: f32 = 4.0;

// Lets a drag on the left edge of the panel shown set its width; while the edge is dragged, the
// width it asks for: from the pointer to the panel's right edge, within `bounds`.
pub(super) fn dragged(ui: &Ui, panel: &Response, bounds: Rangef) -> Option<f32> {
    let shown = panel.rect;
    let edge = Rect::from_min_size(shown.left_top(), vec2(GRIP, shown.height()));
    let response = ui.interact(edge, panel.id.with("edge"), Sense::drag());
    // A dragged edge stays hovered until the drag ends, wherever the pointer goes.
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        let stroke = ui.visuals().widgets.active.bg_stroke;
        let _line = ui.painter().line_segment([shown.left_top(), shown.left_bottom()], stroke);
    }
    let pointer = response.dragged().then(|| response.interact_pointer_pos()).flatten()?;
    Some(Rangef::new(pointer.x, shown.right()).span().clamp(bounds.min, bounds.max))
}
