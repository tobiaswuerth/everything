use serde::{Deserialize, Serialize};

use super::fit;
use super::footprint::Measure;
use super::order::{Column, Direction};
use super::pixels::{points, whole};
use super::placement::Placement;

#[cfg(test)]
mod tests;

// The most tiles the map draws, so that a frame stays quick however many entries are listed.
pub(crate) const MAX_TILES: u16 = 2000;
pub(crate) const MAX_WIDTH: f32 = 4000.0;
const DEFAULT_MAP_WIDTH: f32 = 360.0;
pub(crate) const MIN_TILES: u16 = 10;
pub(crate) const MIN_MAP_WIDTH: f32 = 160.0;
pub(crate) const MAX_SCROLL_MAP_WIDTH: f32 = 400.0;
pub(crate) const MIN_SCROLL_MAP_WIDTH: f32 = 60.0;
pub(crate) const MIN_WIDTH: f32 = 40.0;
const SCROLL_MAP_WIDTH: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnLayout {
    column: Column,
    visible: bool,
    width: f32,
}

// The table's columns: their order, which are shown and how wide they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Columns {
    columns: Vec<ColumnLayout>,
}

// What the window keeps between runs: the table's columns and order, the map beside them, and
// where the window was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "LayoutFile")]
pub(crate) struct Layout {
    columns: Columns,
    list: ListLayout,
    map: MapLayout,
    sort: Sorting,
    window: Placement,
}

// The layout as its file reads, which is kept within bounds when read: 0.6.0 kept whether the
// columns fit the list at the top, where the list's other choices are now.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LayoutFile {
    columns: Columns,
    fit_columns: Option<bool>,
    list: ListLayout,
    map: MapLayout,
    sort: Sorting,
    window: Placement,
}

impl From<LayoutFile> for Layout {
    fn from(file: LayoutFile) -> Self {
        let LayoutFile { columns, fit_columns, mut list, map, sort, window } = file;
        if let Some(fit) = fit_columns {
            list.set_fit_columns(fit);
        }
        Self {
            columns: columns.normalized(),
            list: list.normalized(),
            map: map.normalized(),
            sort,
            window: window.normalized(),
        }
    }
}

// The list's own choices: whether its shown columns are kept as wide as it, as the window or the
// map changes it, and how wide the scroll map beside its scroll bar is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ListLayout {
    fit_columns: bool,
    scroll_map_width: f32,
}

impl Default for ListLayout {
    fn default() -> Self {
        Self { fit_columns: false, scroll_map_width: SCROLL_MAP_WIDTH }
    }
}

impl ListLayout {
    pub(crate) const fn fit_columns(self) -> bool {
        self.fit_columns
    }

    const fn normalized(self) -> Self {
        Self { scroll_map_width: scroll_map_width(self.scroll_map_width), ..self }
    }

    pub(crate) const fn scroll_map_width(self) -> f32 {
        self.scroll_map_width
    }

    pub(crate) const fn set_fit_columns(&mut self, fit: bool) {
        self.fit_columns = fit;
    }

    pub(crate) const fn set_scroll_map_width(&mut self, width: f32) {
        self.scroll_map_width = scroll_map_width(width);
    }
}

// The list's order: the column it is sorted by, and which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Sorting {
    column: Column,
    direction: Direction,
}

impl Default for Sorting {
    fn default() -> Self {
        Self { column: Column::Name, direction: Direction::Ascending }
    }
}

impl Layout {
    pub(crate) const fn columns_mut(&mut self) -> &mut Columns {
        &mut self.columns
    }

    pub(crate) const fn list(&self) -> &ListLayout {
        &self.list
    }

    pub(crate) const fn list_mut(&mut self) -> &mut ListLayout {
        &mut self.list
    }

    pub(crate) const fn map(&self) -> &MapLayout {
        &self.map
    }

    pub(crate) const fn map_mut(&mut self) -> &mut MapLayout {
        &mut self.map
    }

    pub(crate) const fn sort(&self) -> (Column, Direction) {
        (self.sort.column, self.sort.direction)
    }

    pub(crate) const fn sort_as(&mut self, (column, direction): (Column, Direction)) {
        self.sort = Sorting { column, direction };
    }

    pub(crate) const fn window(&self) -> Placement {
        self.window
    }

    pub(crate) const fn window_mut(&mut self) -> &mut Placement {
        &mut self.window
    }
}

// A change to the map's choices, which it keeps within bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MapChange {
    Measure(Measure),
    Shown(bool),
    Tiles(u16),
    Width(f32),
}

// The map beside the table: whether it is shown, how wide, how many tiles at most, and whether
// its tiles weigh sizes or entries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "MapFile")]
pub(crate) struct MapLayout {
    measure: Measure,
    shown: bool,
    tiles: u16,
    width: f32,
}

// The map as its file part reads: 0.5.0 called tiles boxes, and wrote how many levels to show,
// which the map no longer limits.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct MapFile {
    levels: Option<u8>,
    measure: Measure,
    shown: bool,
    #[serde(alias = "boxes")]
    tiles: u16,
    width: f32,
}

impl Default for MapFile {
    fn default() -> Self {
        let MapLayout { measure, shown, tiles, width } = MapLayout::default();
        Self { levels: None, measure, shown, tiles, width }
    }
}

impl From<MapFile> for MapLayout {
    fn from(file: MapFile) -> Self {
        let MapFile { levels: _, measure, shown, tiles, width } = file;
        Self { measure, shown, tiles, width }.normalized()
    }
}

impl Default for MapLayout {
    fn default() -> Self {
        Self { measure: Measure::Bytes, shown: false, tiles: 300, width: DEFAULT_MAP_WIDTH }
    }
}

impl MapLayout {
    pub(crate) fn change(&mut self, change: MapChange) {
        match change {
            MapChange::Measure(measure) => self.measure = measure,
            MapChange::Shown(shown) => self.shown = shown,
            MapChange::Tiles(tiles) => self.tiles = tiles,
            MapChange::Width(width) => self.width = width,
        }
        *self = self.clone().normalized();
    }

    pub(crate) const fn measure(&self) -> Measure {
        self.measure
    }

    fn normalized(self) -> Self {
        let width = if self.width.is_nan() {
            DEFAULT_MAP_WIDTH
        } else {
            self.width.clamp(MIN_MAP_WIDTH, MAX_WIDTH).round()
        };
        Self { tiles: self.tiles.clamp(MIN_TILES, MAX_TILES), width, ..self }
    }

    pub(crate) const fn shown(&self) -> bool {
        self.shown
    }

    pub(crate) const fn tiles(&self) -> u16 {
        self.tiles
    }

    pub(crate) const fn width(&self) -> f32 {
        self.width
    }
}

impl Default for Columns {
    fn default() -> Self {
        let columns = Column::ALL.map(|column| ColumnLayout {
            column,
            visible: Column::SHOWN.contains(&column),
            width: default_width(column),
        });
        Self { columns: columns.to_vec() }
    }
}

impl Columns {
    pub(crate) fn can_hide(&self, column: Column) -> bool {
        !self.is_visible(column) || self.columns.iter().filter(|entry| entry.visible).count() > 1
    }

    pub(crate) fn can_shift(&self, column: Column, side: Side) -> bool {
        neighbour(&self.columns, column, side).is_some()
    }

    // Spreads the room over the shown columns in proportion to their widths; whether any changed.
    pub(crate) fn fit(&mut self, room: u32) -> bool {
        let shown = self.columns.iter().filter(|entry| entry.visible);
        let widths: Vec<u32> = shown.map(|entry| whole(entry.width)).collect();
        let fitted = fit::fitted(&widths, room, (whole(MIN_WIDTH), whole(MAX_WIDTH)));
        let changed = fitted != widths;
        let resized = self.columns.iter_mut().filter(|entry| entry.visible);
        for (entry, width) in resized.zip(fitted) {
            entry.width = points(width);
        }
        changed
    }

    pub(crate) fn is_visible(&self, column: Column) -> bool {
        self.columns.iter().any(|entry| entry.column == column && entry.visible)
    }

    pub(crate) fn normalized(self) -> Self {
        let mut columns: Vec<ColumnLayout> = Vec::with_capacity(Column::ALL.len());
        for entry in self.columns {
            if !columns.iter().any(|kept| kept.column == entry.column) {
                columns.push(ColumnLayout { width: clamped(entry.width, entry.column), ..entry });
            }
        }
        for column in Column::ALL {
            if !columns.iter().any(|kept| kept.column == column) {
                let visible = Column::SHOWN.contains(&column);
                columns.push(ColumnLayout { column, visible, width: default_width(column) });
            }
        }
        let none_visible = !columns.iter().any(|entry| entry.visible);
        for first in columns.iter_mut().take(usize::from(none_visible)) {
            first.visible = true;
        }
        Self { columns }
    }

    pub(crate) fn set_width(&mut self, column: Column, width: f32) {
        for entry in self.columns.iter_mut().filter(|entry| entry.column == column) {
            entry.width = clamped(width, column);
        }
    }

    pub(crate) fn shift(&mut self, column: Column, side: Side) {
        if let Some((from, to)) = neighbour(&self.columns, column, side) {
            self.columns.swap(from, to);
        }
    }

    pub(crate) fn toggle(&mut self, column: Column) {
        let hideable = self.can_hide(column);
        for entry in self.columns.iter_mut().filter(|entry| hideable && entry.column == column) {
            entry.visible = !entry.visible;
        }
    }

    pub(crate) fn visible(&self) -> impl Iterator<Item = (Column, f32)> + '_ {
        self.columns.iter().filter(|entry| entry.visible).map(|entry| (entry.column, entry.width))
    }
}

const fn clamped(width: f32, column: Column) -> f32 {
    if width.is_nan() { default_width(column) } else { width.clamp(MIN_WIDTH, MAX_WIDTH).round() }
}

const fn default_width(column: Column) -> f32 {
    match column {
        Column::Name => 260.0,
        Column::Path => 330.0,
        Column::Size => 90.0,
        Column::Modified | Column::Created => 130.0,
        Column::Type => 80.0,
    }
}

// The column and the nearest visible one on a side of it, as positions.
fn neighbour(columns: &[ColumnLayout], column: Column, side: Side) -> Option<(usize, usize)> {
    match side {
        Side::Left => beside(columns.iter().enumerate().rev(), column),
        Side::Right => beside(columns.iter().enumerate(), column),
    }
}

fn beside<'columns, I>(entries: I, column: Column) -> Option<(usize, usize)>
where
    I: Iterator<Item = (usize, &'columns ColumnLayout)>,
{
    let mut rest = entries.skip_while(|&(_, entry)| entry.column != column);
    let from = rest.next().map(|(from, _)| from);
    let to = rest.find(|&(_, entry)| entry.visible).map(|(to, _)| to);
    from.zip(to)
}

// A scroll map width within bounds, in whole points; one that is no number is as at first.
const fn scroll_map_width(width: f32) -> f32 {
    if width.is_nan() {
        SCROLL_MAP_WIDTH
    } else {
        width.clamp(MIN_SCROLL_MAP_WIDTH, MAX_SCROLL_MAP_WIDTH).round()
    }
}
