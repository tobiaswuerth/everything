use core::sync::atomic::{AtomicUsize, Ordering};

use proptest::prelude::*;

use super::{Catalog, Column, Direction, clicked, keyed_order, meta_key};
use crate::domain::index::{EntryId, Index, Meta, fold};
use crate::test_support::{flat_index, index_of, random_tree};

fn rank_path(index: &Index, ranks: &[usize], id: EntryId) -> Vec<usize> {
    let mut path = vec![ranks[id.slot()]];
    let mut current = index.parent(id);
    while let Some(folder) = current {
        path.push(ranks[folder.slot()]);
        current = index.parent(folder);
    }
    path.reverse();
    path
}

fn catalog() -> Catalog {
    Catalog::new(index_of(&[
        ("D:", Meta::dir(5)),
        ("D:\\b", Meta::dir(6)),
        ("D:\\b\\zeta.txt", Meta::file(10, 9)),
        ("D:\\a b", Meta::dir(7)),
        ("D:\\a b\\Alpha.txt", Meta::file(300, 1)),
        ("D:\\a", Meta::dir(8)),
        ("D:\\a\\alpha.txt", Meta::file(10, 2)),
        ("C:", Meta::dir(4)),
    ]))
}

fn paths(catalog: &Catalog, column: Column) -> Vec<String> {
    catalog.order(column).iter().map(|&id| catalog.index().path(id)).collect()
}

#[test]
fn name_order_ignores_case_then_breaks_ties_by_exact_name() {
    assert_eq!(
        paths(&catalog(), Column::Name),
        [
            "D:\\a",
            "D:\\a b",
            "D:\\a b\\Alpha.txt",
            "D:\\a\\alpha.txt",
            "D:\\b",
            "C:",
            "D:",
            "D:\\b\\zeta.txt",
        ]
    );
}

#[test]
fn path_order_lists_each_folder_in_tree_order_then_by_name() {
    assert_eq!(
        paths(&catalog(), Column::Path),
        [
            "C:",
            "D:",
            "D:\\a",
            "D:\\a b",
            "D:\\b",
            "D:\\a\\alpha.txt",
            "D:\\a b\\Alpha.txt",
            "D:\\b\\zeta.txt",
        ]
    );
}

#[test]
fn size_order_puts_folders_first_then_sizes_then_names() {
    assert_eq!(
        paths(&catalog(), Column::Size),
        [
            "D:\\a",
            "D:\\a b",
            "D:\\b",
            "C:",
            "D:",
            "D:\\a\\alpha.txt",
            "D:\\b\\zeta.txt",
            "D:\\a b\\Alpha.txt",
        ]
    );
}

#[test]
fn modified_order_is_oldest_first() {
    assert_eq!(
        paths(&catalog(), Column::Modified),
        [
            "D:\\a b\\Alpha.txt",
            "D:\\a\\alpha.txt",
            "C:",
            "D:",
            "D:\\b",
            "D:\\a b",
            "D:\\a",
            "D:\\b\\zeta.txt",
        ]
    );
}

#[test]
fn orders_are_computed_once() {
    let catalog = catalog();
    let first = catalog.order(Column::Path).as_ptr();
    assert_eq!(catalog.order(Column::Path).as_ptr(), first);
}

#[test]
fn columns_have_labels_and_directions_flip() {
    let labels: Vec<&str> = Column::ALL.iter().map(|column| column.label()).collect();
    assert_eq!(labels, ["Name", "Path", "Size", "Date Modified", "Date Created", "Type", "Status"]);
    assert_eq!(Direction::Ascending.reversed(), Direction::Descending);
    assert_eq!(Direction::Descending.reversed(), Direction::Ascending);
}

#[test]
fn an_empty_catalog_has_empty_orders() {
    let catalog = Catalog::new(Index::empty());
    assert!(Column::ALL.iter().all(|&column| catalog.order(column).is_empty()));
}

fn is_permutation(index: &Index, order: &[EntryId]) -> bool {
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    sorted == index.ids().collect::<Vec<_>>()
}

fn ascending_by<K, F>(order: &[EntryId], key: F) -> bool
where
    K: PartialOrd,
    F: Fn(EntryId) -> K,
{
    order.windows(2).all(|pair| matches!(pair, [left, right] if key(*left) <= key(*right)))
}

proptest! {
    #[test]
    fn every_order_is_a_sorted_permutation(
        files in prop::collection::vec(("[a-zA-Z]{0,4}", 0..5_u64, -3..3_i64), 0..30)
    ) {
        let catalog = Catalog::new(flat_index(
            files.iter().map(|(name, size, modified)| (name.as_str(), Meta::file(*size, *modified))),
        ));
        let index = catalog.index();
        for column in Column::ALL {
            prop_assert!(is_permutation(index, catalog.order(column)));
        }
        let names = ascending_by(catalog.order(Column::Name), |id| index.names().folded(id).to_owned());
        let sizes = ascending_by(catalog.order(Column::Size), |id| {
            (!index.meta(id).is_dir(), index.meta(id).size())
        });
        let times = ascending_by(catalog.order(Column::Modified), |id| meta_key(Column::Modified, index.meta(id)));
        prop_assert!(names && sizes && times);
    }
}

proptest! {
    #[test]
    fn names_that_fold_alike_follow_their_exact_spelling(
        names in prop::collection::vec("[aAbB\u{e4}\u{c4}\u{3c2}\u{3c3}]{1,2}", 0..30)
    ) {
        let catalog = Catalog::new(flat_index(names.iter().map(|name| (name.as_str(), Meta::file(0, 0)))));
        let index = catalog.index();
        prop_assert!(ascending_by(catalog.order(Column::Name), |id| (fold(index.name(id)), index.name(id))));
    }
}

proptest! {
    #[test]
    fn path_order_is_folder_tree_order_then_name(
        shape in prop::collection::vec((0..40_usize, "[a-cA-C]{0,3}"), 1..40)
    ) {
        let catalog = Catalog::new(random_tree(&shape));
        let index = catalog.index();
        let mut ranks = vec![0_usize; index.len()];
        for (position, id) in catalog.order(Column::Name).iter().enumerate() {
            ranks[id.slot()] = position;
        }
        let mut expected: Vec<EntryId> = index.ids().collect();
        expected.sort_by_key(|&id| {
            (index.parent(id).map(|folder| rank_path(index, &ranks, folder)), ranks[id.slot()])
        });
        prop_assert_eq!(catalog.order(Column::Path), expected.as_slice());
    }
}

#[test]
fn a_prepared_catalog_has_every_order_ready_before_first_use() {
    let catalog = Catalog::prepared(flat_index([("b", Meta::file(2, 0)), ("a", Meta::file(1, 1))]));
    assert!(catalog.orders.iter().all(|order| order.get().is_some()), "sorted up front");
    assert!(catalog.name_ranks.get().is_some() && catalog.levels.get().is_some());
    assert_eq!(catalog.order(Column::Size).len(), 3);
}

#[test]
fn a_sort_key_is_computed_once_per_entry() {
    let names: Vec<String> =
        (0..200_u64).map(|number| format!("f{}", (number * 7919).rem_euclid(200))).collect();
    let index = flat_index(
        names
            .iter()
            .zip(0_u64..)
            .map(|(name, size)| (name.as_str(), Meta::file(size.rem_euclid(13), 0))),
    );
    let catalog = Catalog::new(index);
    let calls = AtomicUsize::new(0);
    let order = keyed_order(catalog.index(), catalog.ranks(), |meta| {
        let _before = calls.fetch_add(1, Ordering::Relaxed);
        meta.size()
    });
    assert_eq!(calls.load(Ordering::Relaxed), catalog.index().len());
    let ranks = catalog.ranks();
    assert!(ascending_by(&order, |id| (catalog.index().meta(id).size(), ranks[id.slot()])));
}

#[test]
fn type_order_puts_folders_first_then_files_without_a_type_then_types_each_by_name() {
    let catalog = Catalog::new(index_of(&[
        ("D:", Meta::dir(0)),
        ("D:\\b.TXT", Meta::file(1, 0)),
        ("D:\\notes", Meta::file(1, 0)),
        ("D:\\a.txt", Meta::file(1, 0)),
        ("D:\\pack.tar.gz", Meta::file(1, 0)),
        ("D:\\photos.d", Meta::dir(0)),
        ("D:\\trailing.", Meta::file(1, 0)),
        ("D:\\c.doc", Meta::file(1, 0)),
    ]));
    assert_eq!(
        paths(&catalog, Column::Type),
        [
            "D:",
            "D:\\photos.d",
            "D:\\notes",
            "D:\\trailing.",
            "D:\\c.doc",
            "D:\\pack.tar.gz",
            "D:\\a.txt",
            "D:\\b.TXT",
        ]
    );
}

#[test]
fn created_order_is_oldest_first_with_unknown_times_last() {
    let catalog = Catalog::new(index_of(&[
        ("D:", Meta::dir(9).with_created(5)),
        ("D:\\new.txt", Meta::file(1, 1).with_created(8)),
        ("D:\\old.txt", Meta::file(1, 2).with_created(-3)),
        ("D:\\unknown.txt", Meta::file(1, 3)),
    ]));
    assert_eq!(
        paths(&catalog, Column::Created),
        ["D:\\old.txt", "D:", "D:\\new.txt", "D:\\unknown.txt"]
    );
}

#[test]
fn a_click_on_the_sorted_column_turns_the_order_round_and_on_another_sorts_it_ascending() {
    let by_size = (Column::Size, Direction::Ascending);
    assert_eq!(clicked(by_size, Column::Size), (Column::Size, Direction::Descending));
    assert_eq!(clicked((Column::Size, Direction::Descending), Column::Size), by_size);
    let descending = (Column::Name, Direction::Descending);
    assert_eq!(clicked(descending, Column::Size), by_size);
}
