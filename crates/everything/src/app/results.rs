use alloc::sync::Arc;
use core::mem;

use super::selection::Selection;
use crate::domain::bits::Bits;
use crate::domain::index::{EntryId, Index, NAMES_BUDGET};
use crate::domain::merge::Renumbering;
use crate::domain::order::{Catalog, Column, Direction};
use crate::domain::rows::{Matches, Rows, sorted};
use crate::domain::search::Query;
use crate::domain::snapshot::Snapshot;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Change<'moved> {
    Fresh,
    Live,
    Renumbered(&'moved Renumbering),
}

#[derive(Debug)]
pub(crate) struct Results {
    column: Column,
    direction: Direction,
    // The generation of the last snapshot that replaced the index as a whole, after a scan or a
    // load, as opposed to live changes.
    fresh: u64,
    generation: u64,
    matches: Matches,
    query: Query,
    rows: Rows,
    selection: Selection,
    snapshot: Arc<Snapshot>,
    // The folders the scan could not read, by slot.
    unreadable: Arc<Bits>,
}

impl Results {
    // How many snapshots have been shown, and the generation of the last that replaced the index
    // as a whole.
    pub(crate) const fn generations(&self) -> (u64, u64) {
        (self.generation, self.fresh)
    }

    pub(crate) fn new() -> Self {
        let empty = Arc::new(Catalog::new(Index::empty()));
        Self {
            column: Column::Name,
            direction: Direction::Ascending,
            fresh: 0,
            generation: 0,
            matches: Matches::default(),
            query: Query::parse(""),
            rows: Rows::Listed(Vec::new()),
            selection: Selection::default(),
            snapshot: Arc::new(Snapshot::new(empty, NAMES_BUDGET)),
            unreadable: Arc::new(Bits::default()),
        }
    }

    // Shows a new snapshot, and the folders of it the scan could not read.
    pub(crate) fn replace(
        &mut self,
        snapshot: Arc<Snapshot>,
        (change, unreadable): (Change<'_>, Bits),
    ) {
        self.unreadable = Arc::new(unreadable);
        let old = mem::replace(&mut self.snapshot, snapshot);
        self.generation = self.generation.saturating_add(1);
        match change {
            Change::Fresh => {
                self.selection.relocate(&old, &self.snapshot);
                self.fresh = self.generation;
            }
            Change::Live => {}
            Change::Renumbered(moved) => self.selection.renumber(moved),
        }
        (self.matches, self.rows) =
            matching(&self.snapshot, (&self.query, &self.unreadable), self.sort());
    }

    pub(crate) fn rows(&self) -> &[EntryId] {
        &self.rows
    }

    pub(crate) fn set_query(&mut self, text: &str) {
        self.query = Query::parse(text);
        (self.matches, self.rows) =
            matching(&self.snapshot, (&self.query, &self.unreadable), self.sort());
    }

    pub(crate) const fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub(crate) const fn sort(&self) -> (Column, Direction) {
        (self.column, self.direction)
    }

    pub(crate) fn sort_as(&mut self, (column, direction): (Column, Direction)) {
        self.column = column;
        self.direction = direction;
        self.rows = ordered(&self.snapshot, &self.matches, self.sort(), &self.unreadable);
    }

    pub(crate) const fn unreadable(&self) -> &Arc<Bits> {
        &self.unreadable
    }

    pub(crate) fn view(&mut self) -> (&Snapshot, &[EntryId], &mut Selection) {
        (&self.snapshot, &self.rows, &mut self.selection)
    }
}

// What the query matches in the snapshot, and its rows in the order asked for.
fn matching(
    snapshot: &Snapshot,
    (query, unreadable): (&Query, &Bits),
    sort: (Column, Direction),
) -> (Matches, Rows) {
    let matches = query.matching(snapshot);
    let rows = ordered(snapshot, &matches, sort, unreadable);
    (matches, rows)
}

// The rows in the order asked for; by status, the folders that cannot be read come first, then the
// rest, each part by name, and sorted the other way the whole order turns round.
fn ordered(
    snapshot: &Snapshot,
    matches: &Matches,
    (column, direction): (Column, Direction),
    unreadable: &Bits,
) -> Rows {
    let rows = sorted(snapshot, matches, column, direction);
    if column != Column::Status {
        return rows;
    }
    let (marked, rest): (Vec<EntryId>, Vec<EntryId>) =
        rows.iter().partition(|id| unreadable.contains(id.slot()));
    let (first, then) =
        if direction == Direction::Ascending { (marked, rest) } else { (rest, marked) };
    let mut listed = first;
    listed.extend(then);
    Rows::Listed(listed)
}
