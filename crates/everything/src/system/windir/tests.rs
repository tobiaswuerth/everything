use std::ffi::OsString;
use std::path::PathBuf;

use super::folder;

#[test]
fn a_full_path_names_the_windows_folder() {
    let windows = OsString::from("C:\\Windows");
    assert_eq!(folder(Some(windows)), Ok(PathBuf::from("C:\\Windows")));
}

#[test]
fn a_missing_empty_or_relative_value_is_an_error_that_says_what_to_set() {
    for windir in [None, Some(OsString::new()), Some(OsString::from("Windows"))] {
        let error = folder(windir).expect_err("no full path");
        assert!(error.starts_with("the WINDIR environment variable does not name"), "{error}");
        assert!(error.contains("set it, usually to C:\\Windows"), "{error}");
    }
}
