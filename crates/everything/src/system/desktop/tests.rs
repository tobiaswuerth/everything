use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{Desktop as _, Explorer, open_argument, reveal_argument};

#[test]
fn paths_are_quoted_and_revealing_selects_the_item() {
    let path = Path::new("C:\\Data Folder\\report 2024.pdf");
    assert_eq!(open_argument(path), "\"C:\\Data Folder\\report 2024.pdf\"");
    assert_eq!(reveal_argument(path), "/select,\"C:\\Data Folder\\report 2024.pdf\"");
}

#[test]
fn explorer_is_started_by_its_full_path() {
    let windows = PathBuf::from(env::var_os("WINDIR").expect("Windows sets WINDIR"));
    let explorer = Explorer::new();
    assert_eq!(
        explorer.program().expect("found"),
        windows.join("explorer.exe"),
        "never the bare name"
    );
}

#[test]
fn without_a_full_windows_folder_explorer_is_not_started_and_the_reason_is_reported() {
    for windows in [None, Some(OsString::new()), Some(OsString::from("Windows"))] {
        let explorer = Explorer::in_windows(windows);
        let error = explorer.program().expect_err("no Windows folder").to_string();
        assert!(error.contains("WINDIR"), "{error}");
        let path = Path::new("C:\\x.txt");
        for outcome in [explorer.open(path), explorer.reveal(path)] {
            assert_eq!(outcome.expect_err("not started").to_string(), error);
        }
    }
}

#[test]
fn a_program_that_cannot_start_is_an_error() {
    let missing = Explorer { program: Ok(PathBuf::from("definitely-not-installed-explorer.exe")) };
    drop(missing.open(Path::new("C:\\x.txt")).expect_err("missing"));
    drop(missing.reveal(Path::new("C:\\x.txt")).expect_err("missing"));
}
