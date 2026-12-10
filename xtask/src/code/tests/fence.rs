use super::one;

const TEXT: &str = "#![expect(unsafe_code, reason = \"calls Windows\")]
fn f() {
    // SAFETY: none needed
    unsafe { g() }
}
unsafe fn g() {}
macro_rules! m { () => { unsafe { g() } }; }
const NOTE: &str = \"unsafe in a string is text\";
";

#[test]
fn unsafe_code_is_allowed_only_inside_the_fenced_module() {
    for fenced in
        ["crates/everything/src/system/win32.rs", "crates/everything/src/system/win32/listing.rs"]
    {
        assert_eq!(one(fenced, TEXT), Vec::<String>::new(), "{fenced}");
    }
    let outside = "crates/everything/src/system/win32x.rs";
    let fence = "crates/everything/src/system/win32";
    assert_eq!(
        one(outside, TEXT),
        [
            format!("{outside}:1: the unsafe_code lint may only be set in {fence}"),
            format!("{outside}:4: unsafe code belongs in {fence}"),
            format!("{outside}:6: unsafe code belongs in {fence}"),
            format!("{outside}:7: unsafe code belongs in {fence}"),
        ]
    );
}
