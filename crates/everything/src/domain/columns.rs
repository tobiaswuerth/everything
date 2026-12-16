use serde::{Deserialize, Serialize};

use super::fit;
use super::order::Column;
use super::pixels::{points, whole};

#[cfg(test)]
mod tests;

// The widest a column or the size map may be, and the narrowest a column may be.
pub(crate) const MAX_WIDTH: f32 = 4000.0;
pub(crate) const MIN_WIDTH: f32 = 40.0;

// What a column's menu ticks: whether a fit leaves its width, and whether it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Locked,
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnLayout {
    column: Column,
    // Whether a fit of the columns leaves this one's width; where not chosen, as the column is by
    // default, which files of 0.6 and earlier never chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    locked: Option<bool>,
    visible: bool,
    width: f32,
}

impl ColumnLayout {
    const fn is(self, mark: Mark) -> bool {
        match (mark, self.locked) {
            (Mark::Locked, Some(locked)) => locked,
            (Mark::Locked, None) => locked_by_default(self.column),
            (Mark::Shown, _) => self.visible,
        }
    }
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
            locked: None,
            visible: Column::SHOWN.contains(&column),
            width: default_width(column),
        });
        Self { columns: columns.to_vec() }
    }
}

impl Columns {
    pub(crate) fn can_hide(&self, column: Column) -> bool {
        !self.is(column, Mark::Shown)
            || self.columns.iter().filter(|entry| entry.visible).count() > 1
    }

    pub(crate) fn can_shift(&self, column: Column, side: Side) -> bool {
        neighbour(&self.columns, column, side).is_some()
    }

    // Spreads the room left by the locked columns over the other shown columns, in proportion to
    // their widths; whether any changed.
    pub(crate) fn fit(&mut self, room: u32) -> bool {
        let (kept, mut free) = unlocked(&mut self.columns, None);
        spread(&mut free, room.saturating_sub(kept))
    }

    pub(crate) fn is(&self, column: Column, mark: Mark) -> bool {
        self.columns.iter().any(|entry| entry.column == column && entry.is(mark))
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
                columns.push(ColumnLayout {
                    column,
                    locked: None,
                    visible,
                    width: default_width(column),
                });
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

    // Shows or hides a column, but never the last one shown; or locks or unlocks its width.
    pub(crate) fn toggle(&mut self, column: Column, mark: Mark) {
        let allowed = mark == Mark::Locked || self.can_hide(column);
        for entry in self.columns.iter_mut().filter(|entry| allowed && entry.column == column) {
            match mark {
                Mark::Locked => entry.locked = Some(!entry.is(Mark::Locked)),
                Mark::Shown => entry.visible = !entry.visible,
            }
        }
    }

    pub(crate) fn visible(&self) -> impl Iterator<Item = (Column, f32)> + '_ {
        self.columns.iter().filter(|entry| entry.visible).map(|entry| (entry.column, entry.width))
    }
}

// Makes a column as wide as its content needs, but no wider than leaves the other unlocked
// columns their least within the room, or within the columns' width where that is more. Where
// the column would then reach past that, the other unlocked columns give way, in proportion to
// their widths; when the columns fill the room, they also share what the column leaves.
pub(crate) fn fit_content(
    columns: &mut Columns,
    column: Column,
    needed: u32,
    (room, filling): (u32, bool),
) {
    let shown = columns.visible().fold(0_u32, |sum, (_, width)| sum.saturating_add(whole(width)));
    let Some((_, was)) = columns.visible().find(|&(listed, _)| listed == column) else {
        return;
    };
    let within = if filling { room } else { room.max(shown) };
    let (kept, mut free) = unlocked(&mut columns.columns, Some(column));
    let least = whole(MIN_WIDTH);
    let floor = least.saturating_mul(u32::try_from(free.len()).unwrap_or(u32::MAX));
    let most = within.saturating_sub(kept).saturating_sub(floor);
    let width = needed.min(most).clamp(least, whole(MAX_WIDTH));
    let reaching = shown.saturating_sub(whole(was)).saturating_add(width);
    if filling || reaching > within {
        let _changed = spread(&mut free, within.saturating_sub(kept).saturating_sub(width));
    }
    columns.set_width(column, points(width));
}

// The shown columns other than the one given: the total width of the locked ones, and the unlocked
// ones themselves.
fn unlocked(columns: &mut [ColumnLayout], except: Option<Column>) -> (u32, Vec<&mut ColumnLayout>) {
    let others = columns.iter_mut().filter(|entry| entry.visible && Some(entry.column) != except);
    let (locked, free): (Vec<_>, Vec<_>) = others.partition(|entry| entry.is(Mark::Locked));
    let kept = locked.iter().fold(0_u32, |total, entry| total.saturating_add(whole(entry.width)));
    (kept, free)
}

// Spreads the room over the columns in proportion to their widths; whether any changed.
fn spread(columns: &mut [&mut ColumnLayout], room: u32) -> bool {
    let widths: Vec<u32> = columns.iter().map(|entry| whole(entry.width)).collect();
    let fitted = fit::fitted(&widths, room, (whole(MIN_WIDTH), whole(MAX_WIDTH)));
    for (entry, &width) in columns.iter_mut().zip(&fitted) {
        entry.width = points(width);
    }
    fitted != widths
}

const fn clamped(width: f32, column: Column) -> f32 {
    if width.is_nan() { default_width(column) } else { width.clamp(MIN_WIDTH, MAX_WIDTH).round() }
}

// Whether a fit leaves the column's width where nothing was chosen: the sizes and dates, which are
// never wider than they need to be, so that the names, paths and types share the room.
const fn locked_by_default(column: Column) -> bool {
    match column {
        Column::Size | Column::Modified | Column::Created | Column::Status => true,
        Column::Name | Column::Path | Column::Type => false,
    }
}

const fn default_width(column: Column) -> f32 {
    match column {
        Column::Name => 260.0,
        Column::Path => 330.0,
        // As wide as a size or a date, and the header above it, in the window's font.
        Column::Size => 60.0,
        Column::Modified | Column::Created => 104.0,
        Column::Type => 80.0,
        Column::Status => 90.0,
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
