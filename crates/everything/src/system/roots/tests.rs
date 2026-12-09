use std::env;
use std::path::PathBuf;

use super::roots_or_drives;

fn roots(configured: &[&str]) -> Vec<PathBuf> {
    roots_or_drives(&configured.iter().map(|&root| root.to_owned()).collect::<Vec<_>>())
}

#[test]
fn configured_roots_are_used_in_order() {
    assert_eq!(roots(&["X:\\data", "Y:\\"]), [PathBuf::from("X:\\data"), PathBuf::from("Y:\\")]);
}

#[test]
fn the_same_folder_in_any_spelling_is_scanned_once() {
    let found = roots(&["X:\\data", "x:\\DATA\\", "X:/data", "X:\\data\\sub\\..", "X:\\data\\.\\"]);
    assert_eq!(found, [PathBuf::from("X:\\data")]);
    let first_spelling = roots(&["x:\\DATA", "X:\\data"]);
    assert_eq!(first_spelling, [PathBuf::from("x:\\DATA")]);
}

#[test]
fn a_folder_inside_another_root_is_covered_by_it() {
    assert_eq!(roots(&["X:\\data\\a\\b", "X:\\data", "X:\\data\\a"]), [PathBuf::from("X:\\data")]);
    assert_eq!(roots(&["X:\\", "X:\\data"]), [PathBuf::from("X:\\")]);
}

#[test]
fn folders_that_only_share_a_name_prefix_are_both_kept() {
    let found = roots(&["X:\\data", "X:\\database", "Y:\\data"]);
    assert_eq!(
        found,
        [PathBuf::from("X:\\data"), PathBuf::from("X:\\database"), PathBuf::from("Y:\\data")]
    );
}

#[test]
fn without_configured_roots_every_present_drive_is_used() {
    let found = roots(&[]);
    let system_drive = env::var("SystemDrive").expect("Windows sets SystemDrive");
    assert!(found.contains(&PathBuf::from(format!("{system_drive}\\"))));
    assert!(found.iter().all(|root| root.is_dir()));
}
