use alloc::collections::BTreeSet;
use core::time::Duration;
use std::collections::HashSet;

use eframe::egui::accesskit::Role;
use eframe::egui::{
    Align2, Button, Color32, DragValue, FontId, Panel, Rect, Response, Sense, Ui, Visuals,
    WidgetInfo, pos2, vec2,
};

use super::format::{bytes, count};
use crate::app::measure::{Measured, Measurer};
use crate::app::results::Results;
use crate::app::selection::Pick;
use crate::domain::footprint::{Footprint, Measure, Weight, landing};
use crate::domain::index::EntryId;
use crate::domain::layout::{
    MAX_BOXES, MAX_LEVELS, MAX_WIDTH, MIN_BOXES, MIN_MAP_WIDTH, MapChange, MapLayout,
};
use crate::domain::snapshot::{Locator, Snapshot};
use crate::domain::treemap::{Item, Placed, Tile, View, plan};

#[cfg(test)]
mod tests;

const BUTTON_SIDE: f32 = 18.0;
// The reference categorical palette for dark and light surfaces, in its fixed order; the
// heaviest top tiles take these hues, any further ones a neutral fill.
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
const TWO_LINES: f32 = 30.0;
// How often a frame looks for a footprint being measured.
const POLL: Duration = Duration::from_millis(50);
// The palest a tile gets, in tenths of the way from its hue to the surface.
const PALEST: u8 = 8;
// A whole number for each arrow key and point dragged: egui's default of a quarter would round
// every keyboard step back to the value it left.
const STEP: f64 = 1.0;
const TEXT_INSET: [f32; 2] = [3.0, 1.0];

// The map beside the table: the footprint of the listed rows as nested tiles.
#[derive(Debug)]
pub(super) struct Map {
    measurer: Measurer,
    opened: BTreeSet<String>,
}

impl Map {
    fn canvas(&mut self, ui: &mut Ui, layout: &MapLayout, measured: &Measured) -> Option<String> {
        let rect = ui.available_rect_before_wrap();
        let snapshot = measured.snapshot();
        let opened = located(snapshot, &self.opened);
        let view =
            View::new(layout.measure(), layout.levels(), &opened, usize::from(layout.boxes()));
        let area = Tile::new(0, 0, whole(rect.width()), whole(rect.height()));
        let tiles = plan(snapshot, measured.footprint(), &view, area);
        if tiles.is_empty() {
            drop(ui.label(empty(snapshot, measured.footprint())));
        }
        let mut jump = None;
        for &tile in &tiles {
            let place = placed_at(tile.tile(), rect);
            // The tip's path is put together only for the tile under the pointer.
            let response = paint(ui, snapshot, tile, place, layout.measure())
                .on_hover_ui(|tip| drop(tip.label(described(snapshot, tile))));
            if response.clicked() {
                jump = target(snapshot, tile.item());
            }
        }
        for tile in tiles {
            let open = matches!(tile.item(), Item::Entry(id) if opened.contains(&id));
            let place = placed_at(tile.tile(), rect);
            if let Some(path) = offer_levels(ui, snapshot, tile, open, place)
                && !self.opened.remove(&path)
            {
                let _added: bool = self.opened.insert(path);
            }
        }
        drop(ui.allocate_rect(rect, Sense::hover()));
        jump
    }

    pub(super) const fn new(measurer: Measurer) -> Self {
        Self { measurer, opened: BTreeSet::new() }
    }

    // Draws the map for the listed rows and gives the path of a tile clicked.
    fn panel(
        &mut self,
        ui: &mut Ui,
        layout: &mut MapLayout,
        results: &Results,
        query: &str,
    ) -> Option<String> {
        let listing = (results.generation(), query.to_owned());
        let problem = self.measurer.measure(listing, results.snapshot(), results.rows()).err();
        let measured = self.measurer.measured();
        let status = problem.or_else(|| match measured.as_ref() {
            Some(map) if map.current() => None,
            Some(_) | None => Some("Measuring\u{2026}".to_owned()),
        });
        if status.is_some() {
            ui.ctx().request_repaint_after(POLL);
        }
        let panel = Panel::right("map")
            .resizable(true)
            .default_size(layout.width())
            .size_range(MIN_MAP_WIDTH..=MAX_WIDTH);
        let shown = panel.show(ui, |inside| {
            controls(inside, layout, status.as_deref());
            let map = measured?;
            self.canvas(inside, layout, &map)
        });
        layout.change(MapChange::Width(shown.response.rect.width()));
        shown.inner
    }

    // Shows the map beside the table when it is chosen, and gives the row of the list that a
    // tile clicked leads to, now selected, for the table to scroll to.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        layout: &mut MapLayout,
        results: &mut Results,
        query: &str,
    ) -> Option<usize> {
        if !layout.shown() {
            return None;
        }
        let path = self.panel(ui, layout, results, query)?;
        reveal(results, &path)
    }
}

// The folders opened further that are still where their paths say; ids change as the index does,
// paths do not.
fn located(snapshot: &Snapshot, paths: &BTreeSet<String>) -> HashSet<EntryId> {
    let mut locator = Locator::new(snapshot);
    paths
        .iter()
        .filter_map(|path| locator.locate(path).filter(|&id| snapshot.path(id) == *path))
        .collect()
}

// A tile with room to show more offers two more levels, and one opened a way back; gives the path
// of the folder whose button was pressed.
fn offer_levels(
    ui: &mut Ui,
    snapshot: &Snapshot,
    tile: Placed,
    opened: bool,
    place: Rect,
) -> Option<String> {
    let Item::Entry(id) = tile.item() else { return None };
    let open = opened && tile.holds();
    if !tile.openable() && !open {
        return None;
    }
    let corner = place.shrink(GAP).right_top();
    let button = Align2::RIGHT_TOP.anchor_size(corner, vec2(BUTTON_SIDE, BUTTON_SIDE));
    let name = snapshot.name(id);
    let (text, what) =
        if open { ("-", "Show fewer levels of") } else { ("+", "Show more levels of") };
    let label = format!("{what} {name}");
    let response = ui.put(button, Button::new(text).small());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_str()));
    response.on_hover_text(label.as_str()).clicked().then(|| snapshot.path(id))
}

fn controls(ui: &mut Ui, layout: &mut MapLayout, status: Option<&str>) {
    drop(ui.horizontal(|row| {
        let mut measure = layout.measure();
        drop(row.selectable_value(&mut measure, Measure::Bytes, "Size"));
        drop(row.selectable_value(&mut measure, Measure::Entries, "Count"));
        let mut levels = layout.levels();
        let levels_label = row.label("Levels");
        let levels_value = row.add(DragValue::new(&mut levels).range(1..=MAX_LEVELS).speed(STEP));
        drop(levels_value.labelled_by(levels_label.id));
        let mut boxes = layout.boxes();
        let boxes_label = row.label("Boxes");
        let boxes_value =
            row.add(DragValue::new(&mut boxes).range(MIN_BOXES..=MAX_BOXES).speed(STEP));
        drop(boxes_value.labelled_by(boxes_label.id));
        for change in
            [MapChange::Measure(measure), MapChange::Levels(levels), MapChange::Boxes(boxes)]
        {
            layout.change(change);
        }
        if let Some(text) = status {
            drop(row.label(text));
        }
    }));
}

fn amount(weight: Weight, measure: Measure) -> String {
    match measure {
        Measure::Bytes => bytes(weight.bytes()),
        Measure::Entries => entries(weight),
    }
}

fn described(snapshot: &Snapshot, tile: Placed) -> String {
    let place = match tile.item() {
        Item::Entry(id) => snapshot.path(id),
        Item::Rest(Some(folder)) => format!("Other entries in {}", snapshot.path(folder)),
        Item::Rest(None) => "Other entries".to_owned(),
    };
    let weight = tile.weight();
    format!("{place}\n{} in {}", bytes(weight.bytes()), entries(weight))
}

// Why a map draws no tile: nothing is listed, or what is listed takes up no space; counted, every
// listed entry weighs one.
fn empty(snapshot: &Snapshot, footprint: &Footprint) -> &'static str {
    if footprint.inside(snapshot, None).entries() == 0 {
        "Nothing listed"
    } else {
        "The listed entries take up no space; Count shows how many there are."
    }
}

fn entries(weight: Weight) -> String {
    match weight.entries() {
        1 => "1 entry".to_owned(),
        many => format!("{} entries", count(many)),
    }
}

// Tiles in the hue of the top tile they lie in, paler the deeper they lie and paler still for files.
fn fill(visuals: &Visuals, tile: Placed, file: bool) -> Color32 {
    let hues = if visuals.dark_mode { DARK } else { LIGHT };
    let own = match tile.item() {
        Item::Entry(_) => hues.get(tile.group()).copied(),
        Item::Rest(_) => None,
    };
    let Some(hue) = own else { return visuals.widgets.inactive.weak_bg_fill };
    let paler = tile.depth().saturating_add(u8::from(file).saturating_mul(2));
    tint(hue, visuals.panel_fill, PALEST.min(4_u8.saturating_add(paler)))
}

fn paint(ui: &Ui, snapshot: &Snapshot, tile: Placed, area: Rect, measure: Measure) -> Response {
    let rect = area.shrink(GAP);
    let visuals = ui.visuals();
    let file = matches!(tile.item(), Item::Entry(id) if !snapshot.meta(id).is_dir());
    let painter = ui.painter_at(rect);
    let _filled = painter.rect_filled(rect, 0.0, fill(visuals, tile, file));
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
    let label = format!("{name}, {value}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_str()));
    response
}

fn placed_at(tile: Tile, area: Rect) -> Rect {
    let at = pos2(points(tile.left()), points(tile.top()));
    let size = vec2(points(tile.width()), points(tile.height()));
    Rect::from_min_size(at, size).translate(area.min.to_vec2())
}

fn points(whole: u32) -> f32 {
    u16::try_from(whole).map_or_else(|_| f32::from(u16::MAX), f32::from)
}

// Selects the row a clicked tile leads to and gives its position.
fn reveal(results: &mut Results, path: &str) -> Option<usize> {
    let (snapshot, rows, selection) = results.view();
    let target = Locator::new(snapshot).locate(path)?;
    let row = landing(snapshot, rows, target)?;
    selection.click(*rows.get(row)?, Pick::Only, rows);
    Some(row)
}

fn target(snapshot: &Snapshot, item: Item) -> Option<String> {
    match item {
        Item::Entry(id) | Item::Rest(Some(id)) => Some(snapshot.path(id)),
        Item::Rest(None) => None,
    }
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

// The whole points in a length, found by halving: a float becomes an integer only through `as`,
// which the lints forbid.
fn whole(length: f32) -> u32 {
    let (mut low, mut high) = (0_u16, u16::MAX);
    while low < high {
        let middle = high.saturating_sub(high.saturating_sub(low).div_euclid(2));
        if f32::from(middle) <= length {
            low = middle;
        } else {
            high = middle.saturating_sub(1);
        }
    }
    u32::from(low)
}
