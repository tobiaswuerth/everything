use alloc::collections::BTreeSet;
use core::time::Duration;
use std::collections::HashSet;

use eframe::egui::emath::Rangef;
use eframe::egui::{Button, DragValue, Panel, Popup, Sense, Spinner, Ui};

use super::edge;
use super::tile::{described, lineage, paint, placed_at};
use crate::app::measure::{Listing, Measured, Measurer};
use crate::app::results::Results;
use crate::app::selection::Pick;
use crate::domain::columns::MAX_WIDTH;
use crate::domain::footprint::{Footprint, Measure, landing};
use crate::domain::index::EntryId;
use crate::domain::layout::{MAX_TILES, MIN_MAP_WIDTH, MIN_TILES, MapChange, MapLayout};
use crate::domain::pixels::whole;
use crate::domain::search;
use crate::domain::snapshot::{Locator, Snapshot, named};
use crate::domain::treemap::{Item, Placed, Tile, View, plan};

#[cfg(test)]
mod tests;

// A listing changed only by live updates is measured again at most this often; meanwhile the
// map keeps showing the last one, so that a busy disk never keeps it measuring.
const LIVE_PAUSE: Duration = Duration::from_secs(3);
const MEASURING: &str = "Measuring\u{2026}";
const SPINNER_SIDE: f32 = 24.0;
// A whole number for each arrow key and point dragged: egui's default of a quarter would round
// every keyboard step back to the value it left.
const STEP: f64 = 1.0;

// What a tile's click or menu asks for: the list to show its entry, or the map to show what a
// folder holds; each by path.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    // Lists only what lies in the folder of the path.
    Filter(String),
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
        let (mut asked, mut pointed) = (None, None);
        for (index, &tile) in tiles.iter().enumerate() {
            let place = placed_at(tile.tile(), rect);
            let response = paint(ui, snapshot, tile, place, layout.measure())
                .on_hover_ui(|tip| drop(tip.label(described(snapshot, tile))));
            pointed = pointed.or_else(|| response.hovered().then_some(index));
            let target = target(snapshot, tile.item());
            if response.clicked() {
                asked = target.clone().map(Asked::List);
            }
            let folder = folder(snapshot, tile.item());
            let menu =
                Popup::context_menu(&response).show(|menu| tile_menu(menu, tile, (target, folder)));
            asked = asked.or_else(|| menu?.inner);
        }
        lineage(ui, &tiles, pointed, rect);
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
    ) -> Option<Asked> {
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
            other @ (Asked::Filter(_) | Asked::List(_)) => Some(other),
        }
    }

    // Shows the map beside the table when it is chosen, at most as wide as the room left to it,
    // and gives the row of the list that a tile led to, now selected, for the table to scroll to.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        layout: &mut MapLayout,
        results: &mut Results,
        (query, now, room): (&mut String, Duration, f32),
    ) -> Option<usize> {
        // Where the list and the strip leave too little room, the map waits until there is some.
        if !layout.shown() || room < MIN_MAP_WIDTH {
            return None;
        }
        match self.panel(ui, layout, results, (query.as_str(), now, room))? {
            Asked::List(path) => reveal(results, &path),
            Asked::Filter(folder) => {
                *query = search::inside(&folder);
                results.set_query(query);
                None
            }
            Asked::Inside(_) => None,
        }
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

// Why a map draws no tile: nothing is listed, or what is listed takes up no space; counted, every
// listed entry weighs one.
fn empty(snapshot: &Snapshot, footprint: &Footprint) -> &'static str {
    if footprint.inside(snapshot, None).entries() == 0 {
        "Nothing listed"
    } else {
        "The listed entries take up no space; Count shows how many there are."
    }
}

// A new search is measured on an empty map, so the old tiles never stand for the new list.
fn measuring(ui: &mut Ui) -> Option<Asked> {
    drop(ui.vertical_centered(|middle| {
        drop(middle.add(Spinner::new().size(SPINNER_SIDE)));
        drop(middle.label(MEASURING));
    }));
    None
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

// The folder a tile's Filter lists: the folder of the tile, or the one a file lies in.
fn folder(snapshot: &Snapshot, item: Item) -> Option<String> {
    let id = match item {
        Item::Entry(id) if !snapshot.meta(id).is_dir() => snapshot.parent(id)?,
        Item::Entry(id) | Item::Rest(Some(id)) => id,
        Item::Rest(None) => return None,
    };
    Some(snapshot.path(id))
}

fn target(snapshot: &Snapshot, item: Item) -> Option<String> {
    match item {
        Item::Entry(id) | Item::Rest(Some(id)) => Some(snapshot.path(id)),
        Item::Rest(None) => None,
    }
}

// What a tile's menu offers: to show what its folder holds inside it, where it has room and holds
// listed entries, and to show its entry in the list.
fn tile_menu(
    ui: &mut Ui,
    tile: Placed,
    (target, folder): (Option<String>, Option<String>),
) -> Option<Asked> {
    let inside = target.clone().filter(|_| tile.openable()).map(Asked::Inside);
    let choices = [
        ("Show inside", inside),
        ("Show in list", target.map(Asked::List)),
        ("Filter", folder.map(Asked::Filter)),
    ];
    let mut chosen = None;
    for (text, asked) in choices {
        if ui.add_enabled(asked.is_some(), Button::new(text)).clicked() {
            chosen = asked;
            ui.close();
        }
    }
    chosen
}
