// The left edge of a panel on the right, which a drag moves to set the panel's width. The panel is
// shown as wide as the layout keeps it, but no wider than its room, and only a drag on its edge
// changes the width kept: a window narrowed for a moment leaves it as chosen.

use eframe::egui::emath::Rangef;
use eframe::egui::{CursorIcon, Rect, Response, Sense, Ui, vec2};

// How far into the panel a press takes its edge: within the panel's margin, clear of what it shows.
const GRIP: f32 = 4.0;

// Lets a drag on the left edge of the panel shown set its width; the width a drag asks for when it
// changes what is shown: the edge moves as far as the pointer did, within `bounds`. A click moves
// nothing, and a drag past what the room allows leaves the width kept as it was.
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
    // How far into the panel the press was, kept until the drag ends: the edge keeps that distance
    // from the pointer, so a click moves nothing, whatever the pointer did before it.
    let grab = response.id;
    if !response.dragged() {
        ui.data_mut(|data| data.remove::<f32>(grab));
        return None;
    }
    let pressed = ui.input(|input| input.pointer.press_origin())?;
    let into = ui.data_mut(|data| {
        *data.get_temp_mut_or_insert_with(grab, || Rangef::new(shown.left(), pressed.x).span())
    });
    let pointer = response.interact_pointer_pos()?;
    let left = Rangef::new(into, pointer.x).span();
    let asked = Rangef::new(left, shown.right()).span().clamp(bounds.min, bounds.max);
    asked.total_cmp(&shown.width()).is_ne().then_some(asked)
}
