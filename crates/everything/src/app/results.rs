use alloc::sync::Arc;

use crate::domain::index::{EntryId, Index};
use crate::domain::order::{Catalog, Column, Direction};
use crate::domain::search::{Query, sorted};

#[derive(Debug)]
pub(crate) struct Results {
    catalog: Arc<Catalog>,
    column: Column,
    direction: Direction,
    generation: u64,
    matches: Vec<EntryId>,
    query: Query,
    rows: Vec<EntryId>,
}

impl Results {
    pub(crate) fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub(crate) const fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn new() -> Self {
        Self {
            catalog: Arc::new(Catalog::new(Index::empty())),
            column: Column::Name,
            direction: Direction::Ascending,
            generation: 0,
            matches: Vec::new(),
            query: Query::parse(""),
            rows: Vec::new(),
        }
    }

    fn refresh_matches(&mut self) {
        self.matches = self.query.matching(self.catalog.index());
        self.refresh_rows();
    }

    fn refresh_rows(&mut self) {
        self.rows = sorted(&self.catalog, &self.matches, self.column, self.direction);
    }

    pub(crate) fn replace_catalog(&mut self, catalog: Arc<Catalog>) {
        self.catalog = catalog;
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

    pub(crate) const fn sort(&self) -> (Column, Direction) {
        (self.column, self.direction)
    }

    pub(crate) fn sort_by(&mut self, column: Column) {
        self.direction =
            if column == self.column { self.direction.reversed() } else { Direction::Ascending };
        self.column = column;
        self.refresh_rows();
    }
}
