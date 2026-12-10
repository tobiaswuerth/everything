use std::io;
use std::path::PathBuf;

use super::identity;
use crate::test_support::{junction, short_path, tree, verbatim};

#[test]
fn every_spelling_of_a_folder_names_the_same_file() {
    let dir = tree(&["data/Long Folder Name/x.txt", "other/y.txt"]);
    let folder = dir.path().join("data").join("Long Folder Name");
    let known = identity(&folder).expect("identified");
    let text = folder.display().to_string();
    junction(&dir.path().join("link"), &folder);
    let spellings = [
        PathBuf::from(text.replace('\\', "/")),
        folder.join("."),
        folder.join("..").join("Long Folder Name"),
        PathBuf::from(format!("{text}\\\\")),
        PathBuf::from(text.to_uppercase()),
        short_path(&folder),
        dir.path().join("link"),
        verbatim(&folder),
    ];
    for spelling in spellings {
        assert_eq!(identity(&spelling).ok(), Some(known), "{}", spelling.display());
    }
    assert_ne!(identity(&dir.path().join("other")).ok(), Some(known));
    let missing = identity(&dir.path().join("missing")).expect_err("no such folder");
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}
