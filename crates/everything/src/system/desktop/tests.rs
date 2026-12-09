use std::path::{Path, PathBuf};

use super::{Desktop as _, Explorer, open_argument, reveal_argument};

fn harmless() -> Explorer {
    Explorer { program: PathBuf::from("whoami.exe") }
}

#[test]
fn paths_are_quoted_and_revealing_selects_the_item() {
    let path = Path::new("C:\\Data Folder\\report 2024.pdf");
    assert_eq!(open_argument(path), "\"C:\\Data Folder\\report 2024.pdf\"");
    assert_eq!(reveal_argument(path), "/select,\"C:\\Data Folder\\report 2024.pdf\"");
}

#[test]
fn explorer_is_started_without_waiting_for_it() {
    let desktop = harmless();
    desktop.open(Path::new("C:\\x.txt")).expect("starts");
    desktop.reveal(Path::new("C:\\x.txt")).expect("starts");
    assert_eq!(Explorer::new().program, PathBuf::from("explorer.exe"));
}

#[test]
fn a_missing_program_is_an_error() {
    let missing = Explorer { program: PathBuf::from("definitely-not-installed-explorer.exe") };
    drop(missing.open(Path::new("C:\\x.txt")).expect_err("missing"));
}
