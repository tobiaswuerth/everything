// The strip between the list and the size map: the list's scroll bar at its right edge and, left of
// it unless the settings turn it off, the scroll map, which marks where the values of the sorted
// column begin along the list, coarse ones always and finer ones where there is room. Around the
// pointer the map is seen through a fisheye lens, so the finer marks show where the pointer is.

use eframe::egui::accesskit::Role;
use eframe::egui::containers::scroll_area::ScrollAreaOutput;
use eframe::egui::emath::{Rangef, lerp, remap, remap_clamp};
use eframe::egui::{
    Align, Align2, CornerRadius, Frame, Id, Label, Layout as Flow, Margin, Panel, Pos2, Rect,
    Response, RichText, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::domain::landmarks::{Mark, marks, row_seen, seen_row};
use crate::domain::layout::{ListLayout, MAX_SCROLL_MAP_WIDTH, MIN_SCROLL_MAP_WIDTH};
use crate::domain::lens::Lens;
use crate::domain::pixels::{points, whole};
use crate::ui::edge;
use crate::ui::theme;

#[cfg(test)]
mod tests;

// Wide enough to grab, with a handle long enough to grab even in a list of millions of rows.
const BAR_WIDTH: f32 = 14.0;
// Around the pointer, a point of the list's length takes up this many more on the map.
const DISTORTION: u32 = 3;
const FINE_SIZE: f32 = 11.0;
// The handle within the bar's width, inset on both sides and fully rounded.
const HANDLE_INSET: f32 = 3.0;
const HANDLE_MIN_LENGTH: f32 = 48.0;
const HANDLE_ROUND: u8 = 4;
// The gap between the list and the map, which keeps the strip's edge clear of the ticks.
const GAP: i8 = 4;
// Where the labels start in the map: past the longest tick and a little space.
const LABELS_FROM: f32 = 12.0;
// The room the list keeps however narrow the window: the size map yields first, and the strip
// down to its least width, STRIP_MIN, which it keeps even where the list then has less.
const LIST_ROOM: f32 = 160.0;
// The widths the scroll map may take.
const MAP_WIDTHS: Rangef = Rangef { min: MIN_SCROLL_MAP_WIDTH, max: MAX_SCROLL_MAP_WIDTH };
// How far a drag must move the list before the bar asks for it: less is already where it is.
const MOVED: f32 = 0.5;
const LABEL_HEIGHT: u32 = 16;
// The strip's width: the gap and the bar alone, and with the map at its least and most.
const BAR_STRIP: f32 = 18.0;
const STRIP_MAX: f32 = 418.0;
const STRIP_MIN: f32 = 78.0;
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

// The bar's hold on the handle, kept from the press until the drag ends: how far below the handle's
// top the pointer holds it, and where the pointer last asked the handle's top to be.
#[derive(Clone, Copy)]
struct Hold {
    grab: f32,
    wanted: Option<f32>,
}

// Reserves the strip right of the list, before the list takes the rest: the bar alone, or the bar
// and the map, as wide as the layout keeps it and the list's room allows; a drag on the strip's
// edge changes the width kept. A gap on the left keeps that edge clear of the map.
pub(super) fn reserve(ui: &mut Ui, mapped: bool, list: &mut ListLayout) -> Rect {
    let frame = Frame::NONE.inner_margin(Margin { left: GAP, ..Margin::ZERO });
    let most = Rangef::new(LIST_ROOM, ui.available_width()).span().clamp(STRIP_MIN, STRIP_MAX);
    let widths = (MAP_WIDTHS, Rangef::new(STRIP_MIN, STRIP_MAX));
    let width = if mapped {
        remap(list.scroll_map_width(), widths.0, widths.1).min(most)
    } else {
        BAR_STRIP
    };
    let panel = Panel::right("scroll strip").show_separator_line(false).frame(frame);
    // The strip is drawn once the list is, outside the panel, so the panel holds its room here.
    let shown = panel.resizable(false).exact_size(width).show(ui, |strip| {
        let room = strip.max_rect();
        strip.expand_to_include_rect(room);
        room
    });
    shown.response.widget_info(|| WidgetInfo::labeled(Role::Group, true, "Scroll strip"));
    let asked = edge::dragged(ui, &shown.response, Rangef::new(STRIP_MIN, most));
    if let Some(strip) = asked.filter(|_| mapped) {
        list.set_scroll_map_width(remap(strip, widths.1, widths.0));
    }
    shown.inner
}

// How wide the size map may be: what is left beside the strip at its least and the list's room.
pub(super) fn room_for_map(ui: &Ui, mapped: bool) -> f32 {
    let least = if mapped { STRIP_MIN } else { BAR_STRIP };
    let beside = Rangef::new(least, ui.available_width()).span();
    Rangef::new(LIST_ROOM, beside).span().max(0.0)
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
    let labels = scroll_map(ui, map, body, (lens, scale));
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
    let (ground, rest, active) = theme::scroll(ui);
    let painter = ui.painter_at(track);
    let _track = painter.rect_filled(track, 0.0, ground);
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
    let colour = if response.dragged() || response.hovered() { active } else { rest };
    let thumb = handle.shrink2(vec2(HANDLE_INSET, 0.0));
    let _handle = painter.rect_filled(thumb, CornerRadius::same(HANDLE_ROUND), colour);
    let hold = grabbed(ui, &response, handle, id);
    let asked = hold.zip(response.interact_pointer_pos()).and_then(|(held, pointer)| {
        let wanted = Rangef::new(held.grab, pointer.y).span();
        // Asked once for each place of the pointer: a list too long for its offsets to be exact
        // settles near the offset asked, and asking again from there would move it back and forth.
        if held.wanted.is_some_and(|last| last.total_cmp(&wanted).is_eq()) {
            return None;
        }
        let _stored =
            ui.data_mut(|data| data.insert_temp(id, Hold { wanted: Some(wanted), ..held }));
        let offset = lerp(0.0..=most, remap_clamp(wanted, track.top()..=lowest, 0.0..=1.0));
        let moved = Rangef::new(offset, body.offset).span().abs() >= MOVED;
        moved.then_some(Scroll::Offset(offset))
    });
    (response.is_pointer_button_down_on(), asked)
}

// The hold on the handle: the pointer where the press on the handle was, or at its middle for a
// press beside it; a click is told only once the press is over, where it was.
fn grabbed(ui: &Ui, response: &Response, handle: Rect, id: Id) -> Option<Hold> {
    if response.drag_started() || response.clicked() {
        let pressed = ui.input(|input| input.pointer.press_origin());
        let pointer = pressed.or_else(|| response.interact_pointer_pos())?;
        let held = if handle.contains(pointer) { pointer.y } else { handle.center().y };
        return Some(Hold { grab: Rangef::new(handle.top(), held).span(), wanted: None });
    }
    if response.dragged() {
        return ui.data(|data| data.get_temp::<Hold>(id));
    }
    None
}

// The map's marks: the rows shown as a band, and the marks of the sorted column with their ticks;
// where each label lies, and the row it begins at.
fn scroll_map(
    ui: &mut Ui,
    map: Rect,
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
    found.iter().map(|mark| (draw_mark(ui, mark, map, body), mark.row())).collect()
}

// A mark: its tick from the map's left edge, longer the coarser it is, and its label right of the
// ticks, all labels starting at one line, a line high and kept within the map; where it lies.
fn draw_mark(ui: &mut Ui, mark: &Mark, map: Rect, body: &Body) -> Rect {
    let level = usize::from(mark.level());
    let length = TICKS.get(level).or(TICKS.last()).copied().unwrap_or_default();
    let point = below(body.rect.left_top(), points(mark.at()));
    let tick = Align2::LEFT_CENTER.anchor_size(pos2(map.left(), point.y), vec2(length, 0.0));
    let ink = ui.visuals().text_color();
    let _tick = ui
        .painter_at(map)
        .line_segment([tick.left_center(), tick.right_center()], Stroke::new(1.0, ink));
    let from = below(body.rect.left_top(), points(mark.top()));
    let start = Align2::LEFT_TOP.anchor_size(map.left_top(), vec2(LABELS_FROM, 0.0)).right();
    let lines = Rangef::new(from.y, below(from, points(LABEL_HEIGHT)).y);
    let room = Rect::from_x_y_ranges(start..=map.right(), lines);
    let text = RichText::new(mark.text());
    let shown = if level == 0 { text.strong() } else { text.weak().size(FINE_SIZE) };
    let label = Label::new(shown).truncate().selectable(false);
    let layout = Flow::left_to_right(Align::Center);
    let _placed = ui.new_child(UiBuilder::new().max_rect(room).layout(layout)).add(label);
    room
}
