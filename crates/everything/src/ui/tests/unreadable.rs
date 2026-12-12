// Folders the scan cannot read: marked in the list, and sorted together from the status bar.

use std::fs;

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;

use super::{fixture, hover_for_tip, open, prepare, row_order, settle};
use crate::test_support::{Locked, write_file};

#[test]
fn an_unreadable_folder_is_marked_and_the_status_bar_sorts_such_folders_first() {
    let dir = fixture();
    let secret = dir.path().join("data").join("secret");
    write_file(&secret.join("hidden.txt"), b"");
    let _locked = Locked::new(&secret);
    prepare(dir.path(), &[&dir.path().join("data")]);
    let mut harness = open(dir.path());
    hover_for_tip(&mut harness, "secret");
    assert!(harness.query_by_label_contains("cannot be read").is_some(), "a tip says why");
    harness.get_by_label("1 not readable").click();
    settle(&mut harness);
    let _status = harness.get_by_role_and_label(Role::ColumnHeader, "Status, sorted ascending");
    assert_eq!(row_order(&harness, &["secret", "docs", "music"])[0], "secret");
    assert!(harness.query_by_label("Unreadable").is_some(), "its status");
    harness.get_by_label("1 not readable").click();
    settle(&mut harness);
    let again = harness.query_by_role_and_label(Role::ColumnHeader, "Status, sorted ascending");
    assert!(again.is_some(), "a second click leaves the column shown");
    harness.get_by_role_and_label(Role::ColumnHeader, "Status, sorted ascending").click();
    settle(&mut harness);
    let _turned = harness.get_by_role_and_label(Role::ColumnHeader, "Status, sorted descending");
    assert_eq!(row_order(&harness, &["secret", "docs", "music"])[2], "secret", "last");
    assert!(fs::read_dir(&secret).is_err(), "still unreadable");
}
