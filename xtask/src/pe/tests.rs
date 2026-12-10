use super::{has_icon, imported_dlls};
use crate::test_support::executable;

#[test]
fn direct_and_delayed_imports_are_listed_in_order() {
    let image = executable(&["KERNEL32.dll", "VCRUNTIME140.dll"], &["msvcp140.dll"], &[]);
    assert_eq!(
        imported_dlls(&image),
        Ok(vec![
            "KERNEL32.dll".to_owned(),
            "VCRUNTIME140.dll".to_owned(),
            "msvcp140.dll".to_owned()
        ])
    );
    assert_eq!(imported_dlls(&executable(&[], &[], &[])), Ok(Vec::new()));
}

#[test]
fn files_that_are_not_64_bit_executables_are_rejected() {
    let image = executable(&["KERNEL32.dll"], &[], &[]);
    let mut no_pe = image.clone();
    no_pe[64] = b'X';
    let mut pe32 = image.clone();
    pe32[88] = 0x0B;
    pe32[89] = 0x01;
    let cases: [(&[u8], &str); 5] = [
        (b"", "not a Windows executable"),
        (b"MZ", "the file ends before offset 0x3c"),
        (&image[..80], "the file ends before offset 0x58"),
        (&no_pe, "no PE header"),
        (&pe32, "not a 64-bit executable"),
    ];
    for (bytes, expected) in cases {
        assert_eq!(imported_dlls(bytes), Err(expected.to_owned()));
    }
}

#[test]
fn tables_outside_the_image_are_errors() {
    let image = executable(&["KERNEL32.dll"], &[], &[]);
    let mut stray = image.clone();
    stray[88 + 112 + 8 + 1] = 0x70;
    assert_eq!(imported_dlls(&stray), Err("the address 0x7000 lies in no section".to_owned()));
    stray[88 + 112 + 8 + 1] = 0x20;
    assert_eq!(imported_dlls(&stray), Err("the address 0x2000 lies in no section".to_owned()));
    let name = image.windows(12).position(|window| window == b"KERNEL32.dll").expect("name");
    let unterminated = &image[..name + 12];
    assert!(imported_dlls(unterminated).is_err_and(|error| error.ends_with("has no end")));
    let truncated = &image[..0x200 + 4];
    assert!(imported_dlls(truncated).is_err_and(|error| error.starts_with("the file ends")));
}

#[test]
fn an_icon_group_with_images_among_the_resources_is_found() {
    let with = |resources: &[u32]| has_icon(&executable(&["KERNEL32.dll"], &[], resources));
    assert_eq!(with(&[3, 14, 16]), Ok(true));
    assert_eq!(with(&[3, 16]), Ok(false), "images without a group");
    assert_eq!(with(&[14, 16]), Ok(false), "a group without images");
    assert_eq!(with(&[]), Ok(false), "no resources at all");
    let mut stray = executable(&[], &[], &[14]);
    stray[217] = 0x70;
    assert_eq!(has_icon(&stray), Err("the address 0x7000 lies in no section".to_owned()));
    drop(has_icon(b"MZ").expect_err("too short"));
}
