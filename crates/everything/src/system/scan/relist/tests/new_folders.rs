use core::slice;
use std::fs;

use super::super::super::tests::{relative, rules, run};
use super::super::super::{Progress, ScanError};
use super::super::relist;
use super::{listing, listings, live, merged, snapshot_of};
use crate::domain::index::BuildError;
use crate::test_support::{tree, write_file};

#[test]
fn a_file_replaced_by_a_folder_is_scanned_as_a_new_folder() {
    let dir = tree(&["data/x", "data/keep.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    fs::remove_file(root.join("x")).expect("removed");
    write_file(&root.join("x").join("inner.txt"), b"i");
    let index = merged(&live(&snapshot_of(old), slice::from_ref(&root), &rules));
    assert_eq!(listing(index, &root), relative(run(slice::from_ref(&root), &rules), &root).0);
}

#[test]
fn a_new_folder_whose_names_do_not_fit_fails_the_relist() {
    let dir = tree(&["data/a.txt"]);
    let root = dir.path().join("data");
    let rules = rules(&[], &[]);
    let (old, _) = run(slice::from_ref(&root), &rules).into_parts();
    write_file(&root.join("new").join("n.txt"), b"n");
    let outcome = relist(&snapshot_of(old), &listings(&[root]), &rules, &Progress::default(), 1);
    let error = outcome.map(|relisted| relisted.into_parts().0.len());
    assert_eq!(error, Err(ScanError::Build(BuildError::Full)));
}
