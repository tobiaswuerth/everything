use std::env;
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
    assert_eq!(Explorer::new().program, windows.join("explorer.exe"), "never the bare name");
}

#[test]
fn a_program_that_cannot_start_is_an_error() {
    let missing = Explorer { program: PathBuf::from("definitely-not-installed-explorer.exe") };
    drop(missing.open(Path::new("C:\\x.txt")).expect_err("missing"));
    drop(missing.reveal(Path::new("C:\\x.txt")).expect_err("missing"));
}
