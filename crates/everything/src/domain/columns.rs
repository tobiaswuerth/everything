use serde::{Deserialize, Serialize};

use super::fit;
use super::order::Column;
use super::pixels::{points, whole};

#[cfg(test)]
mod tests;

// The widest a column or the size map may be, and the narrowest a column may be.
pub(crate) const MAX_WIDTH: f32 = 4000.0;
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
