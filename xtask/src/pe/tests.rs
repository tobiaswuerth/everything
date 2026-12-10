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
    let cases: [(&[u8], &str); 8] = [
        (b"", "not a Windows executable"),
        (b"MZ", "the file ends before offset 0x3c"),
        (&image[..66], "the file ends before offset 0x40"),
        (&image[..71], "the file ends before offset 0x46"),
        (&image[..80], "the file ends before offset 0x54"),
        (&image[..88], "the file ends before offset 0x58"),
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

#[test]
fn a_truncated_image_is_an_error_at_every_length() {
    let imports = [
        executable(&["KERNEL32.dll", "USER32.dll"], &["msvcp140.dll"], &[3, 14]),
        executable(&[], &["msvcp140.dll"], &[]),
        executable(&["KERNEL32.dll"], &[], &[]),
    ];
    let resources = executable(&[], &[], &[3, 14]);
    for image in &imports {
        let used = image.iter().rposition(|&byte| byte != 0).expect("holds data");
        for length in 0..=used {
            let cut = &image[..length];
            assert!(imported_dlls(cut).is_err(), "{length} bytes of {used}");
            drop(has_icon(cut));
        }
    }
    let used = resources.iter().rposition(|&byte| byte != 0).expect("holds data");
    for length in 0..=used {
        let cut = &resources[..length];
        assert!(has_icon(cut).is_err(), "{length} bytes of {used}");
        drop(imported_dlls(cut));
    }
}

#[test]
fn addresses_that_overflow_or_miss_every_section_are_errors() {
    let image = executable(&["KERNEL32.dll"], &[], &[]);
    let mut overflowing = image.clone();
    overflowing[208..212].copy_from_slice(&0x1020_u32.to_le_bytes());
    overflowing[348..352].copy_from_slice(&0xFFFF_FFF0_u32.to_le_bytes());
    assert_eq!(
        imported_dlls(&overflowing),
        Err("the address 0x1020 lies in no section".to_owned())
    );
    let mut nameless = image;
    nameless[0x200 + 12..0x200 + 16].copy_from_slice(&0x7000_u32.to_le_bytes());
    assert_eq!(imported_dlls(&nameless), Err("the address 0x7000 lies in no section".to_owned()));
}

#[test]
fn a_section_header_cut_short_matches_no_address() {
    let image = executable(&["KERNEL32.dll"], &[], &[]);
    for length in [336, 340, 344, 350] {
        assert_eq!(
            imported_dlls(&image[..length]),
            Err("the address 0x1000 lies in no section".to_owned()),
            "{length} bytes"
        );
    }
}
