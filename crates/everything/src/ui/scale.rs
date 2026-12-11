// What the scroll map marks along a list sorted by a column, from coarse to fine: first letters,
// the folders below the indexed one, round sizes, years, months and days, and types.

use eframe::egui::{Rect, Ui};

use super::format::{Formatter, kind, round_size};
use super::strip::{self, Body, Scale, Scroll};
use crate::app::results::Results;
use crate::domain::index::EntryId;
use crate::domain::order::Column;
use crate::domain::snapshot::Snapshot;

#[cfg(test)]
mod tests;

// Draws the strip beside the list, its map marking the column the list is sorted by; what it asks
// the list to do next.
pub(super) fn strip(
    ui: &mut Ui,
    (place, body): (Rect, &Body),
    results: &Results,
    formatter: &Formatter,
) -> Option<Scroll> {
    let (column, _) = results.sort();
    let (snapshot, rows) = (results.snapshot(), results.rows());
    let marked = |row: usize, level: u8| {
        rows.get(row)
            .map_or_else(String::new, |&id| label(column, (snapshot, id), level, formatter))
    };
    let scale = Scale::new(&marked, levels(column), rows.len());
    strip::show(ui, place, body, &scale)
}

// How many levels of detail the scroll map has for a column.
pub(super) const fn levels(column: Column) -> u8 {
    match column {
        Column::Name | Column::Path | Column::Modified | Column::Created => 3,
        Column::Size => 2,
        Column::Type | Column::Status => 1,
    }
}

// What the scroll map marks an entry with in a list sorted by the column, at a level of detail.
pub(super) fn label(
    column: Column,
    (snapshot, id): (&Snapshot, EntryId),
    level: u8,
    formatter: &Formatter,
) -> String {
    let meta = snapshot.meta(id);
    match column {
        Column::Name => initials(snapshot.folded(id), level),
        Column::Path => folder(snapshot, id, level),
        Column::Size => round_size(meta, level == 0),
        Column::Modified => formatter.date(meta.modified(), level),
        Column::Created => formatter.date(meta.created(), level),
        Column::Type => kind(snapshot.name(id), meta.is_dir()),
        // The few folders that cannot be read lead the list; the map marks nothing.
        Column::Status => String::new(),
    }
}

// The first letters of a name, one more per level, the first in capitals; # for a name that does
// not begin with a letter, at every level.
fn initials(folded: &str, level: u8) -> String {
    let mut letters = folded.chars().take(usize::from(level).saturating_add(1));
    match letters.next() {
        Some(first) if first.is_alphabetic() => first.to_uppercase().chain(letters).collect(),
        Some(_) | None => "#".to_owned(),
    }
}

// The folder an entry lies in at a depth below the indexed one: the top folder at level 0 (the
// indexed folder itself for an entry directly in it), the one within that at level 1, and so on;
// none for an entry that lies less deep.
fn folder(snapshot: &Snapshot, id: EntryId, level: u8) -> String {
    let mut chain: Vec<EntryId> = Vec::new();
    let mut current = snapshot.parent(id);
    while let Some(folder) = current {
        chain.push(folder);
        current = snapshot.parent(folder);
    }
    chain.reverse();
    let below = chain.get(usize::from(level).saturating_add(1)).copied();
    let found = if level == 0 { below.or_else(|| chain.first().copied()) } else { below };
    found.map_or_else(String::new, |folder| snapshot.name(folder).to_owned())
}
