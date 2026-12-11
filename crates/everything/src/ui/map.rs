use alloc::collections::BTreeSet;
use core::time::Duration;
use std::collections::HashSet;

use eframe::egui::accesskit::Role;
use eframe::egui::emath::Rangef;
use eframe::egui::{
    Align2, Button, Color32, DragValue, FontId, Panel, Popup, Rect, Response, Sense, Spinner,
    Stroke, StrokeKind, Ui, Visuals, WidgetInfo, pos2, vec2,
};

use super::edge;
use super::format::{bytes, count};
use crate::app::measure::{Listing, Measured, Measurer};
use crate::app::results::Results;
use crate::app::selection::Pick;
use crate::domain::columns::MAX_WIDTH;
use crate::domain::footprint::{Footprint, Measure, Weight, landing};
use crate::domain::index::EntryId;
use crate::domain::layout::{MAX_TILES, MIN_MAP_WIDTH, MIN_TILES, MapChange, MapLayout};
use crate::domain::pixels::{points, whole};
use crate::domain::snapshot::{Locator, Snapshot, named};
use crate::domain::treemap::{Item, Placed, Tile, View, plan};

#[cfg(test)]
mod tests;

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
// A listing changed only by live updates is measured again at most this often; meanwhile the
// map keeps showing the last one, so that a busy disk never keeps it measuring.
const LIVE_PAUSE: Duration = Duration::from_secs(3);
const MEASURING: &str = "Measuring\u{2026}";
// How tall and wide a tile must be for one line of its label, and for a second.
const NAMED: (f32, f32) = (14.0, 30.0);
const OUTLINE_WIDTH: f32 = 1.0;
// How pale a region's own tile is, and the palest a tile gets, in tenths of the way from its hue
// to the surface.
const PALE: u8 = 3;
const PALEST: u8 = 8;
const SPINNER_SIDE: f32 = 24.0;
// A whole number for each arrow key and point dragged: egui's default of a quarter would round
// every keyboard step back to the value it left.
const STEP: f64 = 1.0;
const TEXT_INSET: [f32; 2] = [3.0, 1.0];
const TWO_LINES: f32 = 30.0;

// What a tile's click or menu asks for: the list to show its entry, or the map to show what a
// folder holds; each by path.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Inside(String),
    List(String),
}

// The map beside the table: the footprint of the listed rows as nested tiles.
#[derive(Debug)]
pub(super) struct Map {
    // The listing last asked to be measured, the index it was of, and when.
    asked: Option<(Listing, u64, Duration)>,
    // The folders asked to be shown inside, by path: ids change as the index does, paths do not.
    drilled: BTreeSet<String>,
    measurer: Measurer,
}

impl Map {
    fn canvas(&self, ui: &mut Ui, layout: &MapLayout, measured: &Measured) -> Option<Asked> {
        let rect = ui.available_rect_before_wrap();
        let snapshot = measured.snapshot();
        let drilled = located(snapshot, &self.drilled);
        let view = View::new(layout.measure(), usize::from(layout.tiles()), &drilled);
        let area = Tile::new(0, 0, whole(rect.width()), whole(rect.height()));
        let tiles = plan(snapshot, measured.footprint(), &view, area);
        if tiles.is_empty() {
            drop(ui.label(empty(snapshot, measured.footprint())));
        }
        let mut asked = None;
        for tile in tiles {
            let place = placed_at(tile.tile(), rect);
            let response = paint(ui, snapshot, tile, place, layout.measure())
                .on_hover_ui(|tip| drop(tip.label(described(snapshot, tile))));
            let target = target(snapshot, tile.item());
            if response.clicked() {
                asked = target.clone().map(Asked::List);
            }
            let menu = Popup::context_menu(&response).show(|menu| tile_menu(menu, tile, target));
            asked = asked.or_else(|| menu?.inner);
        }
        drop(ui.allocate_rect(rect, Sense::hover()));
        asked
    }

    // The listing to measure: the one shown now, except that one changed only by live updates
    // waits until the pause after the last one asked for has passed.
    fn listing(&mut self, ui: &Ui, results: &Results, query: &str, now: Duration) -> Listing {
        let current = (results.generation(), query.to_owned());
        let held = self.asked.as_ref().and_then(|(asked, fresh, at)| {
            let live = asked.1 == query && *fresh == results.fresh();
            let wait = at.saturating_add(LIVE_PAUSE).checked_sub(now).filter(|_| live);
            match wait {
                _ if *asked == current => Some((asked.clone(), None)),
                Some(left) if !left.is_zero() => Some((asked.clone(), Some(left))),
                Some(_) | None => None,
            }
        });
        if let Some((asked, wait)) = held {
            if let Some(left) = wait {
                ui.ctx().request_repaint_after(left);
            }
            return asked;
        }
        self.asked = Some((current.clone(), results.fresh(), now));
        current
    }

    pub(super) const fn new(measurer: Measurer) -> Self {
        Self { asked: None, drilled: BTreeSet::new(), measurer }
    }

    // Draws the map for the listed rows and gives the path of the entry a tile led to.
    fn panel(
        &mut self,
        ui: &mut Ui,
        layout: &mut MapLayout,
        results: &Results,
        (query, now, room): (&str, Duration, f32),
    ) -> Option<String> {
        let listing = self.listing(ui, results, query, now);
        let problem = self.measurer.measure(listing, results.snapshot(), results.rows()).err();
        // A footprint of another search no longer fits the list: the map waits for its own.
        let measured = self.measurer.measured().filter(|map| map.search() == query);
        let most = MAX_WIDTH.min(room);
        let panel = Panel::right("map").resizable(false).exact_size(layout.width().min(most));
        let shown = panel.show(ui, |inside| {
            let reload = controls(inside, layout, problem.as_deref());
            let asked = match (&problem, measured.as_ref()) {
                (Some(_), _) => None,
                (None, Some(map)) => self.canvas(inside, layout, map),
                (None, None) => measuring(inside),
            };
            (reload, asked)
        });
        let bounds = Rangef::new(MIN_MAP_WIDTH, most);
        if let Some(width) = edge::dragged(ui, &shown.response, bounds) {
            layout.change(MapChange::Width(width));
        }
        let (reload, asked) = shown.inner;
        if reload {
            self.drilled.clear();
            self.asked = None;
        }
        match asked? {
            Asked::Inside(path) => {
                let _added: bool = self.drilled.insert(path);
                None
            }
            Asked::List(path) => Some(path),
        }
    }

    // Shows the map beside the table when it is chosen, at most as wide as the room left to it,
    // and gives the row of the list that a tile led to, now selected, for the table to scroll to.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        layout: &mut MapLayout,
        results: &mut Results,
        shown: (&str, Duration, f32),
    ) -> Option<usize> {
        // Where the list and the strip leave too little room, the map waits until there is some.
        if !layout.shown() || shown.2 < MIN_MAP_WIDTH {
            return None;
        }
        let path = self.panel(ui, layout, results, shown)?;
        reveal(results, &path)
    }
}

// The folders asked to be shown inside that are still where their paths say.
fn located(snapshot: &Snapshot, paths: &BTreeSet<String>) -> HashSet<EntryId> {
    let mut locator = Locator::new(snapshot);
    paths
        .iter()
        .filter_map(|path| locator.locate(path).filter(|&id| snapshot.path(id) == *path))
        .collect()
}

fn amount(weight: Weight, measure: Measure) -> String {
    match measure {
        Measure::Bytes => bytes(weight.bytes()),
        Measure::Entries => entries(weight),
    }
}

// The measure, the most tiles, and Reload, which shows the map as at first again; gives whether
// Reload was clicked.
fn controls(ui: &mut Ui, layout: &mut MapLayout, problem: Option<&str>) -> bool {
    // Wrapped, so that the controls never make the map wider than the room it was given.
    ui.horizontal_wrapped(|row| {
        let mut measure = layout.measure();
        for (choice, label) in [(Measure::Bytes, "Size"), (Measure::Entries, "Count")] {
            // Framed while not chosen too, like the Size map button, so that both read as buttons.
            let button = Button::selectable(measure == choice, label).frame_when_inactive(true);
            if row.add(button).clicked() {
                measure = choice;
            }
        }
        let mut tiles = layout.tiles();
        let tiles_label = row.label("Tiles");
        let tiles_value =
            row.add(DragValue::new(&mut tiles).range(MIN_TILES..=MAX_TILES).speed(STEP));
        drop(tiles_value.labelled_by(tiles_label.id));
        for change in [MapChange::Measure(measure), MapChange::Tiles(tiles)] {
            layout.change(change);
        }
        let reload = row.button("Reload").on_hover_text("Show the map as at first").clicked();
        if let Some(text) = problem {
            drop(row.label(text));
        }
        reload
    })
    .inner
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

// Tiles in the hue of their region, in its shade, and a step paler for files; the rest of a folder
// and the frames of folders split into regions are neutral.
fn fill(visuals: &Visuals, tile: Placed, file: bool) -> Color32 {
    let hues = if visuals.dark_mode { DARK } else { LIGHT };
    let own = tile.group().and_then(|group| hues.get(group).copied());
    let Some(hue) = own else { return visuals.widgets.inactive.weak_bg_fill };
    let paler = tile.shade().saturating_add(u8::from(file));
    tint(hue, visuals.panel_fill, PALEST.min(PALE.saturating_add(paler)))
}

// A new search is measured on an empty map, so the old tiles never stand for the new list.
fn measuring(ui: &mut Ui) -> Option<Asked> {
    drop(ui.vertical_centered(|middle| {
        drop(middle.add(Spinner::new().size(SPINNER_SIDE)));
        drop(middle.label(MEASURING));
    }));
    None
}

// A tile with its outline, its label as far as it has room, and a stronger outline while the
// pointer is on it; the response senses clicks for the tile.
fn paint(ui: &Ui, snapshot: &Snapshot, tile: Placed, area: Rect, measure: Measure) -> Response {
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

fn placed_at(tile: Tile, area: Rect) -> Rect {
    let at = pos2(points(tile.left()), points(tile.top()));
    let size = vec2(points(tile.width()), points(tile.height()));
    Rect::from_min_size(at, size).translate(area.min.to_vec2())
}

// Selects the row a tile led to and gives its position. The path is looked up among files too,
// so a file's tile leads to the file and not to the folder that holds it.
fn reveal(results: &mut Results, path: &str) -> Option<usize> {
    let (snapshot, rows, selection) = results.view();
    let target = Locator::listing(snapshot, named).locate(path)?;
    let (row, id) = landing(snapshot, rows, target)?;
    selection.click(id, Pick::Only, rows);
    Some(row)
}

fn target(snapshot: &Snapshot, item: Item) -> Option<String> {
    match item {
        Item::Entry(id) | Item::Rest(Some(id)) => Some(snapshot.path(id)),
        Item::Rest(None) => None,
    }
}

// What a tile's menu offers: to show what its folder holds inside it, where it has room and holds
// listed entries, and to show its entry in the list.
fn tile_menu(ui: &mut Ui, tile: Placed, target: Option<String>) -> Option<Asked> {
    let inside = target.clone().filter(|_| tile.openable()).map(Asked::Inside);
    let choices = [("Show inside", inside), ("Show in list", target.map(Asked::List))];
    let mut chosen = None;
    for (text, asked) in choices {
        if ui.add_enabled(asked.is_some(), Button::new(text)).clicked() {
            chosen = asked;
            ui.close();
        }
    }
    chosen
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
