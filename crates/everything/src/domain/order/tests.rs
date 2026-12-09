use proptest::prelude::*;

use super::{Catalog, Column, Direction};
use crate::domain::index::{EntryId, Index, IndexBuilder, MAX_NAME_BYTES, Meta};
use crate::test_support::index_of;

fn random_tree(shape: &[(usize, String)]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let mut ids: Vec<EntryId> = Vec::new();
    for (choice, name) in shape {
        let parent = ids.get(*choice).copied();
        ids.push(builder.push(parent, name, Meta::dir(0)).expect("fits"));
    }
    builder.finish()
}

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
    assert_eq!(labels, ["Name", "Path", "Size", "Date Modified"]);
    assert_eq!(Direction::Ascending.reversed(), Direction::Descending);
    assert_eq!(Direction::Descending.reversed(), Direction::Ascending);
}

#[test]
fn an_empty_catalog_has_empty_orders() {
    let catalog = Catalog::new(Index::empty());
    assert!(Column::ALL.iter().all(|&column| catalog.order(column).is_empty()));
}

fn flat_index(files: &[(String, u64, i64)]) -> Index {
    let mut builder = IndexBuilder::new(MAX_NAME_BYTES);
    let root = builder.push(None, "R:", Meta::dir(0)).expect("root fits");
    for (name, size, modified) in files {
        let _id = builder.push(Some(root), name, Meta::file(*size, *modified)).expect("fits");
    }
    builder.finish()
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
        let catalog = Catalog::new(flat_index(&files));
        let index = catalog.index();
        for column in Column::ALL {
            prop_assert!(is_permutation(index, catalog.order(column)));
        }
        let names = ascending_by(catalog.order(Column::Name), |id| index.names().folded(id).to_owned());
        let sizes = ascending_by(catalog.order(Column::Size), |id| {
            (!index.meta(id).is_dir(), index.meta(id).size())
        });
        let times = ascending_by(catalog.order(Column::Modified), |id| index.meta(id).modified());
        prop_assert!(names && sizes && times);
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
