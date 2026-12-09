use core::iter;
use std::path::{Path, PathBuf};

use super::Changes;

fn folders(changes: &Changes) -> Vec<&Path> {
    changes.folders().collect()
}

#[test]
fn a_changed_entry_names_the_folder_whose_listing_changed() {
    let file = Changes::entry(Path::new("C:\\data\\docs\\a.txt"));
    assert_eq!(folders(&file), [Path::new("C:\\data\\docs")]);
    assert!(!file.arrived(Path::new("C:\\data\\docs\\a.txt")));
    assert_eq!(folders(&Changes::entry(Path::new("C:\\"))), [Path::new("C:\\")], "a root");
    assert!(!file.was_lost());
}

#[test]
fn an_arrival_changes_its_folder_and_is_remembered_by_its_own_path() {
    let arrival = Changes::arrival(PathBuf::from("C:\\data\\docs"));
    assert_eq!(folders(&arrival), [Path::new("C:\\data")]);
    assert!(arrival.arrived(Path::new("C:\\data\\docs")));
    assert!(!arrival.arrived(Path::new("C:\\data")), "its folder only changed");
}

#[test]
fn merged_changes_hold_every_folder_and_arrival_once_and_remember_a_loss() {
    let all: Changes = [
        Changes::listing(PathBuf::from("C:\\b")),
        Changes::arrival(PathBuf::from("C:\\a\\new")),
        Changes::lost(),
        Changes::listing(PathBuf::from("C:\\a")),
    ]
    .into_iter()
    .collect();
    assert_eq!(folders(&all), [Path::new("C:\\a"), Path::new("C:\\b")]);
    assert!(all.arrived(Path::new("C:\\a\\new")));
    assert!(!all.arrived(Path::new("C:\\b")));
    assert!(all.was_lost());
    assert_eq!(iter::empty().collect::<Changes>(), Changes::default());
}
