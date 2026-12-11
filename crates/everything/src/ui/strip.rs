// The strip between the list and the size map: the list's scroll bar at its right edge and, left of
// it unless the settings turn it off, the scroll map, which marks where the values of the sorted
// column begin along the list, coarse ones always and finer ones where there is room. Around the
// pointer the map is seen through a fisheye lens, so the finer marks show where the pointer is.

use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::emath::{Rangef, lerp, remap, remap_clamp};
use eframe::egui::{
    Align, Align2, Frame, Id, Label, Layout as Flow, Panel, Pos2, Rect, Response, RichText, Sense,
    Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::domain::landmarks::{Mark, marks, row_seen, seen_row};
use crate::domain::lens::Lens;
use crate::domain::pixels::{points, whole};

// Wide enough to grab, with a handle long enough to grab even in a list of millions of rows.
const BAR_WIDTH: f32 = 14.0;
// Around the pointer, a point of the list's length takes up this many more on the map.
const DISTORTION: u32 = 3;
const FINE_SIZE: f32 = 11.0;
const HANDLE_MIN_LENGTH: f32 = 48.0;
const LABEL_GAP: f32 = 3.0;
// How far a drag must move the list before the bar asks for it: less is already where it is.
const MOVED: f32 = 0.5;
const LABEL_HEIGHT: u32 = 16;
const STRIP_WIDTH: f32 = 110.0;
// The ticks of the marks, longer the coarser they are.
const TICKS: [f32; 3] = [9.0, 6.0, 3.0];

// Where the list's rows lie on screen, how tall they are in all, how far they are scrolled, and the
// first and last row shown.
#[derive(Clone, Copy, Debug)]
pub(super) struct Body {
    content: f32,
    offset: f32,
    rect: Rect,
    shown: (usize, usize),
}

impl Body {
    pub(super) fn new(scrolled: &ScrollAreaOutput<()>, shown: (usize, usize)) -> Self {
        Self {
            content: scrolled.content_size.y,
            offset: scrolled.state.clamped_offset().y,
            rect: scrolled.inner_rect,
            shown,
        }
    }
}

// What the strip asks of the list: to scroll so far, or to show a row at its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Scroll {
    Offset(f32),
    Row(usize),
}

// The marks of the sorted column: how many rows the list has, how many levels of detail, and the
// label of a row at a level.
pub(super) struct Scale<'label> {
    label: &'label dyn Fn(usize, u8) -> String,
    levels: u8,
    rows: usize,
}

impl<'label> Scale<'label> {
    pub(super) const fn new(
        label: &'label dyn Fn(usize, u8) -> String,
        levels: u8,
        rows: usize,
    ) -> Self {
        Self { label, levels, rows }
    }
}

// Reserves the strip right of the list, before the list takes the rest: the bar alone, or the map
// and the bar.
pub(super) fn reserve(ui: &mut Ui, mapped: bool) -> Rect {
    let width = if mapped { STRIP_WIDTH } else { BAR_WIDTH };
    let panel = Panel::right("scroll strip").exact_size(width).resizable(false);
    panel.show_separator_line(false).frame(Frame::NONE).show(ui, |strip| strip.max_rect()).inner
}

// Draws the strip in its place along the list's body; what it asks the list to do next.
pub(super) fn show(ui: &mut Ui, place: Rect, body: &Body, scale: &Scale<'_>) -> Option<Scroll> {
    let edge = pos2(place.right(), body.rect.top());
    let track = Align2::RIGHT_TOP.anchor_size(edge, vec2(BAR_WIDTH, body.rect.height()));
    let id = ui.scope_id().with("scroll strip");
    let (bar, scrolled) = scroll_bar(ui, track, body, id);
    let map = Rect::from_x_y_ranges(place.left()..=track.left(), body.rect.y_range());
    if map.width() <= 0.0 {
        return scrolled;
    }
    let response = ui.interact(map, id.with("map"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Group, true, "Scroll map"));
    let _block = ui.painter_at(map).rect_filled(map, 0.0, ui.visuals().faint_bg_color);
    if body.content <= body.rect.height() {
        return scrolled;
    }
    let focus = ui
        .input(|input| input.pointer.hover_pos())
        .filter(|pointer| place.contains(*pointer) || bar)
        .map(|pointer| whole(Rangef::new(body.rect.top(), pointer.y).span()));
    let length = whole(body.rect.height());
    let lens = focus
        .map_or_else(|| Lens::flat(length), |focused| Lens::focused(length, focused, DISTORTION));
    let labels = scroll_map(ui, (map, track), body, (lens, scale));
    let clicked = response.clicked().then(|| response.interact_pointer_pos()).flatten();
    let row = clicked.map(|pointer| {
        let on = labels.iter().find(|(room, _)| room.contains(pointer)).map(|&(_, row)| row);
        let seen = whole(Rangef::new(body.rect.top(), pointer.y).span());
        Scroll::Row(on.unwrap_or_else(|| row_seen(lens, scale.rows, seen)))
    });
    row.or(scrolled)
}

// The point a distance below another.
fn below(point: Pos2, distance: f32) -> Pos2 {
    Rect::from_min_size(point, vec2(0.0, distance)).max
}

// The bar: a track the height of the list's body and a handle as long as the share of the rows
// shown, which a drag moves and a press beside it brings under the pointer. Whether the bar is
// held, wherever the pointer has moved since, and the offset it asks for.
fn scroll_bar(ui: &Ui, track: Rect, body: &Body, id: Id) -> (bool, Option<Scroll>) {
    let response = ui.interact(track, id.with("bar"), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::ScrollBar, true, "Scroll bar"));
    let visuals = ui.visuals();
    let painter = ui.painter_at(track);
    let _track = painter.rect_filled(track, 0.0, visuals.extreme_bg_color);
    let viewport = body.rect.height();
    if body.content <= viewport {
        return (false, None);
    }
    let length = remap(viewport, 0.0..=body.content, 0.0..=track.height());
    let size = vec2(BAR_WIDTH, length.max(HANDLE_MIN_LENGTH).min(track.height()));
    let lowest = Align2::LEFT_BOTTOM.anchor_size(track.left_bottom(), size).top();
    let most = Rangef::new(viewport, body.content).span();
    let top = lerp(track.top()..=lowest, remap_clamp(body.offset, 0.0..=most, 0.0..=1.0));
    let handle = Align2::LEFT_TOP.anchor_size(pos2(track.left(), top), size);
    let style = if response.dragged() {
        &visuals.widgets.active
    } else if response.hovered() {
        &visuals.widgets.hovered
    } else {
        &visuals.widgets.inactive
    };
    let _handle = painter.rect_filled(handle, 3.0, style.fg_stroke.color);
    let grab = grabbed(ui, &response, handle, id);
    let asked = grab.zip(response.interact_pointer_pos()).and_then(|(held, pointer)| {
        let wanted = Rangef::new(held, pointer.y).span();
        let offset = lerp(0.0..=most, remap_clamp(wanted, track.top()..=lowest, 0.0..=1.0));
        let moved = Rangef::new(offset, body.offset).span().abs() >= MOVED;
        moved.then_some(Scroll::Offset(offset))
    });
    (response.is_pointer_button_down_on(), asked)
}

// How far below the handle's top the pointer holds it: where the press on the handle was, or its
// middle for a press beside it; a click is told only once the press is over, where it was. Kept
// from the press until the drag ends.
fn grabbed(ui: &Ui, response: &Response, handle: Rect, id: Id) -> Option<f32> {
    let key = id.with("grab");
    if response.drag_started() || response.clicked() {
        let pressed = ui.input(|input| input.pointer.press_origin());
        let pointer = pressed.or_else(|| response.interact_pointer_pos())?;
        let held = if handle.contains(pointer) { pointer.y } else { handle.center().y };
        let grab = Rangef::new(handle.top(), held).span();
        let _stored = ui.data_mut(|data| data.insert_temp(key, grab));
        return Some(grab);
    }
    if response.dragged() {
        return ui.data(|data| data.get_temp::<f32>(key));
    }
    None
}

// The map's marks: the rows shown as a band, and the marks of the sorted column with their ticks
// against the bar; where each label lies, and the row it begins at.
fn scroll_map(
    ui: &mut Ui,
    (map, track): (Rect, Rect),
    body: &Body,
    (lens, scale): (Lens, &Scale<'_>),
) -> Vec<(Rect, usize)> {
    let visuals = ui.visuals();
    let painter = ui.painter_at(map);
    let at = |seen: u32| below(body.rect.left_top(), points(seen));
    let (first, last) = body.shown;
    let shown = Rangef::new(
        at(seen_row(lens, scale.rows, first)).y,
        at(seen_row(lens, scale.rows, last.saturating_add(1))).y,
    );
    let band = visuals.selection.bg_fill.gamma_multiply(0.4);
    let _shown = painter.rect_filled(Rect::from_x_y_ranges(map.x_range(), shown), 0.0, band);
    let found = marks(scale.rows, (lens, LABEL_HEIGHT), scale.levels, scale.label);
    found.iter().map(|mark| (draw_mark(ui, mark, (map, track), body), mark.row())).collect()
}

// A mark: its tick against the bar, longer the coarser it is, and its label left of the tick, a
// line high and kept within the map; where the label lies.
fn draw_mark(ui: &mut Ui, mark: &Mark, (map, track): (Rect, Rect), body: &Body) -> Rect {
    let level = usize::from(mark.level());
    let length = TICKS.get(level).or(TICKS.last()).copied().unwrap_or_default();
    let point = below(body.rect.left_top(), points(mark.at()));
    let tick = Align2::RIGHT_CENTER.anchor_size(pos2(track.left(), point.y), vec2(length, 0.0));
    let ink = ui.visuals().text_color();
    let _tick = ui
        .painter_at(map)
        .line_segment([tick.left_center(), tick.right_center()], Stroke::new(1.0, ink));
    let from = below(body.rect.left_top(), points(mark.top()));
    let to = Align2::RIGHT_CENTER.anchor_size(tick.left_center(), vec2(LABEL_GAP, 0.0)).left();
    let lines = Rangef::new(from.y, below(from, points(LABEL_HEIGHT)).y);
    let room = Rect::from_x_y_ranges(map.left()..=to, lines);
    let text = RichText::new(mark.text());
    let shown = if level == 0 { text.strong() } else { text.weak().size(FINE_SIZE) };
    let label = Label::new(shown).truncate().selectable(false);
    let layout = Flow::right_to_left(Align::Center);
    let _placed = ui.new_child(UiBuilder::new().max_rect(room).layout(layout)).add(label);
    room
}
