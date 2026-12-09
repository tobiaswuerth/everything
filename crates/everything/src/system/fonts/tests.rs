use std::ffi::OsString;
use std::fs;
use std::path::Path;

use super::{fonts_in, load, windows_fonts};
use crate::test_support::{tree, write_file};

fn names(dir: &Path) -> (Vec<&'static str>, Option<String>) {
    let (files, problem) = load(dir).into_parts();
    (files.into_iter().map(|file| file.into_parts().0).collect(), problem)
}

#[test]
fn present_fonts_are_read_in_preference_order_and_missing_ones_skipped() {
    let dir = tree(&[]);
    write_file(&dir.path().join("malgun.ttf"), b"korean");
    write_file(&dir.path().join("segoeui.ttf"), b"latin");
    write_file(&dir.path().join("Nirmala.ttf"), b"indic");
    assert_eq!(names(dir.path()), (vec!["Segoe UI", "Malgun Gothic", "Nirmala UI"], None));
    let (files, _) = load(dir.path()).into_parts();
    let bytes: Vec<Vec<u8>> = files.into_iter().map(|file| file.into_parts().1).collect();
    assert_eq!(bytes, [b"latin".to_vec(), b"korean".to_vec(), b"indic".to_vec()]);
}

#[test]
fn the_first_of_several_file_names_wins() {
    let dir = tree(&[]);
    write_file(&dir.path().join("Nirmala.ttc"), b"collection");
    write_file(&dir.path().join("Nirmala.ttf"), b"single");
    let (files, _) = load(dir.path()).into_parts();
    let bytes: Vec<Vec<u8>> = files.into_iter().map(|file| file.into_parts().1).collect();
    assert_eq!(bytes, [b"collection".to_vec()]);
}

#[test]
fn a_font_that_exists_but_cannot_be_read_is_reported() {
    let dir = tree(&[]);
    fs::create_dir_all(dir.path().join("segoeui.ttf")).expect("a folder in its place");
    let (found, problem) = names(dir.path());
    assert_eq!(found, Vec::<&str>::new());
    assert!(problem.is_some_and(|text| text.starts_with("could not read fonts: segoeui.ttf (")));
}

#[test]
fn without_a_full_windows_folder_no_fonts_load_and_the_reason_is_reported() {
    for windows in [None, Some(OsString::new()), Some(OsString::from("Windows"))] {
        let (files, problem) = fonts_in(windows).into_parts();
        assert_eq!(files.len(), 0);
        let message = problem.expect("reported");
        assert!(message.starts_with("could not read fonts: "), "{message}");
        assert!(message.contains("WINDIR"), "{message}");
    }
}

#[test]
fn the_windows_font_folder_provides_segoe_ui() {
    let (files, problem) = windows_fonts().into_parts();
    assert_eq!(problem, None);
    assert!(files.into_iter().any(|file| file.into_parts().0 == "Segoe UI"));
}
