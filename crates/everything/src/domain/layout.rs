use serde::{Deserialize, Serialize};

use super::fit;
use super::footprint::Measure;
use super::order::{Column, Direction};
use super::pixels::{points, whole};
use super::placement::Placement;

#[cfg(test)]
mod tests;

// The most tiles the map draws, so that a frame stays quick however many entries are listed.
pub(crate) const MAX_BOXES: u16 = 2000;
// The most levels the map shows at once; a folder opened further shows more.
pub(crate) const MAX_LEVELS: u8 = 8;
pub(crate) const MAX_WIDTH: f32 = 4000.0;
const DEFAULT_MAP_WIDTH: f32 = 360.0;
pub(crate) const MIN_BOXES: u16 = 10;
pub(crate) const MIN_MAP_WIDTH: f32 = 160.0;
pub(crate) const MIN_WIDTH: f32 = 40.0;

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
#[serde(default, deny_unknown_fields)]
pub(crate) struct Layout {
    columns: Columns,
    // Whether the shown columns are kept as wide as the list, as the window or the map changes it.
    fit_columns: bool,
    map: MapLayout,
    sort: Sorting,
    window: Placement,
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

    pub(crate) const fn fit_columns(&self) -> bool {
        self.fit_columns
    }

    pub(crate) const fn map(&self) -> &MapLayout {
        &self.map
    }

    pub(crate) const fn map_mut(&mut self) -> &mut MapLayout {
        &mut self.map
    }

    pub(crate) fn normalized(self) -> Self {
        Self {
            columns: self.columns.normalized(),
            map: self.map.normalized(),
            window: self.window.normalized(),
            ..self
        }
    }

    pub(crate) const fn set_fit_columns(&mut self, fit: bool) {
        self.fit_columns = fit;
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
    Boxes(u16),
    Levels(u8),
    Measure(Measure),
    Shown(bool),
    Width(f32),
}

// The map beside the table: whether it is shown, how wide, how many levels and tiles at most, and
// whether its tiles weigh sizes or entries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct MapLayout {
    boxes: u16,
    levels: u8,
    measure: Measure,
    shown: bool,
    width: f32,
}

impl Default for MapLayout {
    fn default() -> Self {
        Self {
            boxes: 300,
            levels: 3,
            measure: Measure::Bytes,
            shown: false,
            width: DEFAULT_MAP_WIDTH,
        }
    }
}

impl MapLayout {
    pub(crate) const fn boxes(&self) -> u16 {
        self.boxes
    }

    pub(crate) fn change(&mut self, change: MapChange) {
        match change {
            MapChange::Boxes(boxes) => self.boxes = boxes,
            MapChange::Levels(levels) => self.levels = levels,
            MapChange::Measure(measure) => self.measure = measure,
            MapChange::Shown(shown) => self.shown = shown,
            MapChange::Width(width) => self.width = width,
        }
        *self = self.clone().normalized();
    }

    pub(crate) const fn levels(&self) -> u8 {
        self.levels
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
        Self {
            boxes: self.boxes.clamp(MIN_BOXES, MAX_BOXES),
            levels: self.levels.clamp(1, MAX_LEVELS),
            width,
            ..self
        }
    }

    pub(crate) const fn shown(&self) -> bool {
        self.shown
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
