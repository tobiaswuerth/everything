use alloc::sync::Arc;

use super::selection::Selection;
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
    generation: u64,
    matches: Matches,
    query: Query,
    rows: Rows,
    selection: Selection,
    snapshot: Arc<Snapshot>,
}

impl Results {
    pub(crate) const fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn new() -> Self {
        let empty = Arc::new(Catalog::new(Index::empty()));
        Self {
            column: Column::Name,
            direction: Direction::Ascending,
            generation: 0,
            matches: Matches::default(),
            query: Query::parse(""),
            rows: Rows::Listed(Vec::new()),
            selection: Selection::default(),
            snapshot: Arc::new(Snapshot::new(empty, NAMES_BUDGET)),
        }
    }

    fn refresh_matches(&mut self) {
        self.matches = self.query.matching(&self.snapshot);
        self.rows = sorted(&self.snapshot, &self.matches, self.column, self.direction);
    }

    pub(crate) fn replace(&mut self, snapshot: Arc<Snapshot>, change: Change<'_>) {
        match change {
            Change::Fresh => self.selection = Selection::default(),
            Change::Live => {}
            Change::Renumbered(moved) => self.selection.renumber(moved),
        }
        self.snapshot = snapshot;
        self.generation = self.generation.saturating_add(1);
        self.refresh_matches();
    }

    pub(crate) fn rows(&self) -> &[EntryId] {
        &self.rows
    }

    pub(crate) fn set_query(&mut self, text: &str) {
        self.query = Query::parse(text);
        self.refresh_matches();
    }

    pub(crate) const fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub(crate) const fn sort(&self) -> (Column, Direction) {
        (self.column, self.direction)
    }

    pub(crate) fn sort_by(&mut self, column: Column) {
        self.direction =
            if column == self.column { self.direction.reversed() } else { Direction::Ascending };
        self.column = column;
        self.rows = sorted(&self.snapshot, &self.matches, self.column, self.direction);
    }

    pub(crate) fn view(&mut self) -> (&Snapshot, &[EntryId], &mut Selection) {
        (&self.snapshot, &self.rows, &mut self.selection)
    }
}
