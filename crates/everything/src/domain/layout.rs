use serde::{Deserialize, Serialize};

use super::order::Column;

#[cfg(test)]
mod tests;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Layout {
    columns: Vec<ColumnLayout>,
}

impl Default for Layout {
    fn default() -> Self {
        let columns = Column::ALL.map(|column| ColumnLayout {
            column,
            visible: true,
            width: default_width(column),
        });
        Self { columns: columns.to_vec() }
    }
}

impl Layout {
    pub(crate) fn can_hide(&self, column: Column) -> bool {
        !self.is_visible(column) || self.columns.iter().filter(|entry| entry.visible).count() > 1
    }

    pub(crate) fn can_shift(&self, column: Column, side: Side) -> bool {
        neighbour(&self.columns, column, side).is_some()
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
                columns.push(ColumnLayout { column, visible: true, width: default_width(column) });
            }
        }
        if !columns.iter().any(|entry| entry.visible)
            && let Some(first) = columns.first_mut()
        {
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
        if let (Some(from), Some(to)) =
            (position(&self.columns, column), neighbour(&self.columns, column, side))
        {
            self.columns.swap(from, to);
        }
    }

    pub(crate) fn signature(&self) -> String {
        self.visible().map(|(column, _)| column.label()).collect::<Vec<_>>().join("|")
    }

    pub(crate) fn toggle(&mut self, column: Column) {
        if self.can_hide(column)
            && let Some(entry) = self.columns.iter_mut().find(|entry| entry.column == column)
        {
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
        Column::Path => 380.0,
        Column::Size => 90.0,
        Column::Modified => 130.0,
    }
}

fn neighbour(columns: &[ColumnLayout], column: Column, side: Side) -> Option<usize> {
    let at = position(columns, column)?;
    let is_visible = |index: &usize| columns.get(*index).is_some_and(|entry| entry.visible);
    match side {
        Side::Left => (0..at).rev().find(is_visible),
        Side::Right => (at.saturating_add(1)..columns.len()).find(is_visible),
    }
}

fn position(columns: &[ColumnLayout], column: Column) -> Option<usize> {
    columns.iter().position(|entry| entry.column == column)
}
