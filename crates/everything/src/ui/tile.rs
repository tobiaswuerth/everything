// One tile of the size map as it is drawn: its fill in the hue of its region, its outline and
// label, and the outlines that show where the tile under the pointer lies.

use core::iter;

use eframe::egui::accesskit::Role;
use eframe::egui::{
    Align2, Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, Visuals, WidgetInfo,
    pos2, vec2,
};

use super::format::{bytes, count};
use crate::domain::footprint::{Measure, Weight};
use crate::domain::pixels::points;
use crate::domain::snapshot::Snapshot;
use crate::domain::treemap::{Item, Placed, Tile};

// The reference categorical palette for dark and light surfaces, in its fixed order; the largest
// regions take these hues, any further ones a neutral fill.
const DARK: [Color32; 8] = [
    Color32::from_rgb(0x33, 0x8c, 0xed),
    Color32::from_rgb(0xe7, 0x66, 0x24),
    Color32::from_rgb(0x00, 0xa8, 0x88),
    Color32::from_rgb(0xd2, 0x8e, 0x05),
    Color32::from_rgb(0xe2, 0x4d, 0x8b),
    Color32::from_rgb(0x0a, 0xac, 0x23),
    Color32::from_rgb(0x98, 0x87, 0xef),
    Color32::from_rgb(0xeb, 0x62, 0x63),
];
// The 2 px between neighbouring tiles.
const GAP: f32 = 1.0;
const HOVER_WIDTH: f32 = 2.0;
const LINEAGE_WIDTH: f32 = 1.5;
const LABEL_SIZE: f32 = 12.0;
const LIGHT: [Color32; 8] = [
    Color32::from_rgb(0x25, 0x7d, 0xe0),
    Color32::from_rgb(0xf4, 0x72, 0x30),
    Color32::from_rgb(0x00, 0xb8, 0x94),
    Color32::from_rgb(0xf2, 0xa6, 0x00),
    Color32::from_rgb(0xee, 0x7f, 0xac),
    Color32::from_rgb(0x00, 0x8a, 0x17),
    Color32::from_rgb(0x6a, 0x4c, 0xe2),
    Color32::from_rgb(0xec, 0x46, 0x47),
];
const LINE: f32 = 14.0;
// How tall and wide a tile must be for one line of its label, and for a second.
const NAMED: (f32, f32) = (14.0, 30.0);
const OUTLINE_WIDTH: f32 = 1.0;
// How pale a region's own tile is, and the palest a tile gets, in tenths of the way from its hue
// to the surface.
const PALE: u8 = 3;
const PALEST: u8 = 8;
const TEXT_INSET: [f32; 2] = [3.0, 1.0];
const TWO_LINES: f32 = 30.0;

fn amount(weight: Weight, measure: Measure) -> String {
    match measure {
        Measure::Bytes => bytes(weight.bytes()),
        Measure::Entries => entries(weight),
    }
}

pub(super) fn described(snapshot: &Snapshot, tile: Placed) -> String {
    let place = match tile.item() {
        Item::Entry(id) => snapshot.path(id),
        Item::Rest(Some(folder)) => format!("Other entries in {}", snapshot.path(folder)),
        Item::Rest(None) => "Other entries".to_owned(),
    };
    let weight = tile.weight();
    format!("{place}\n{} in {}", bytes(weight.bytes()), entries(weight))
}

fn entries(weight: Weight) -> String {
    match weight.entries() {
        1 => "1 entry".to_owned(),
        many => format!("{} entries", count(many)),
    }
}

// Tiles in the hue of their region, in its shade, and a step paler for files; the rest of a folder
// and the frames of folders split into regions are neutral.
fn fill(visuals: &Visuals, tile: Placed, file: bool) -> Color32 {
    let hues = if visuals.dark_mode { DARK } else { LIGHT };
    let own = tile.group().and_then(|group| hues.get(group).copied());
    let Some(hue) = own else { return visuals.widgets.inactive.weak_bg_fill };
    let paler = tile.shade().saturating_add(u8::from(file));
    tint(hue, visuals.panel_fill, PALEST.min(PALE.saturating_add(paler)))
}

// Outlines the tiles that hold the one under the pointer, up to the top, so that where it lies
// shows where hues repeat; in a style of their own, beside the stronger outline of the tile itself.
pub(super) fn lineage(ui: &Ui, tiles: &[Placed], pointed: Option<usize>, area: Rect) {
    let parent = |index: usize| tiles.get(index)?.parent();
    let painter = ui.painter_at(area);
    let stroke = Stroke::new(LINEAGE_WIDTH, ui.visuals().strong_text_color());
    for holder in iter::successors(pointed.and_then(parent), |&index| parent(index)) {
        if let Some(tile) = tiles.get(holder) {
            let rect = placed_at(tile.tile(), area).shrink(GAP);
            let _outline = painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
        }
    }
}

// A tile with its outline, its label as far as it has room, and a stronger outline while the
// pointer is on it; the response senses clicks for the tile.
pub(super) fn paint(
    ui: &Ui,
    snapshot: &Snapshot,
    tile: Placed,
    area: Rect,
    measure: Measure,
) -> Response {
    let rect = area.shrink(GAP);
    let visuals = ui.visuals();
    let file = matches!(tile.item(), Item::Entry(id) if !snapshot.meta(id).is_dir());
    let painter = ui.painter_at(rect);
    let outline = Stroke::new(OUTLINE_WIDTH, visuals.widgets.noninteractive.bg_stroke.color);
    let _filled = painter.rect(rect, 0.0, fill(visuals, tile, file), outline, StrokeKind::Inside);
    let (name, value) = (title(snapshot, tile.item()), amount(tile.weight(), measure));
    let (font, color) = (FontId::proportional(LABEL_SIZE), visuals.text_color());
    let text = rect.shrink2(vec2(TEXT_INSET[0], TEXT_INSET[1]));
    if rect.height() >= NAMED.0 && rect.width() >= NAMED.1 {
        let first = if tile.holds() { format!("{name}  {value}") } else { name.clone() };
        let _first: Rect =
            painter.text(text.left_top(), Align2::LEFT_TOP, first, font.clone(), color);
        if !tile.holds() && rect.height() >= TWO_LINES {
            let below = text.translate(vec2(0.0, LINE)).left_top();
            let _second: Rect = painter.text(below, Align2::LEFT_TOP, value.clone(), font, color);
        }
    }
    let response = ui.interact(rect, ui.scope_id().with(("map tile", tile.item())), Sense::click());
    if response.hovered() {
        let pointed = Stroke::new(HOVER_WIDTH, visuals.strong_text_color());
        let _hover = painter.rect_stroke(rect, 0.0, pointed, StrokeKind::Inside);
    }
    let label = format!("{name}, {value}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_str()));
    response
}

pub(super) fn placed_at(tile: Tile, area: Rect) -> Rect {
    let at = pos2(points(tile.left()), points(tile.top()));
    let size = vec2(points(tile.width()), points(tile.height()));
    Rect::from_min_size(at, size).translate(area.min.to_vec2())
}

// Mixes a hue with the surface, so many tenths of the way towards it.
fn tint(hue: Color32, surface: Color32, tenths: u8) -> Color32 {
    let (kept, moved) = (u16::from(10_u8.saturating_sub(tenths)), u16::from(tenths.min(10)));
    let mix = |from: u8, to: u8| {
        let mixed = u16::from(from)
            .saturating_mul(kept)
            .saturating_add(u16::from(to).saturating_mul(moved));
        u8::try_from(mixed.div_euclid(10)).unwrap_or(u8::MAX)
    };
    Color32::from_rgb(
        mix(hue.r(), surface.r()),
        mix(hue.g(), surface.g()),
        mix(hue.b(), surface.b()),
    )
}

fn title(snapshot: &Snapshot, item: Item) -> String {
    match item {
        Item::Entry(id) => snapshot.name(id).to_owned(),
        Item::Rest(_) => "Other".to_owned(),
    }
}
