use super::super::{check, fence};
use super::one;
use crate::test_support::write_file;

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

#[test]
fn the_unsafe_code_lint_is_set_in_no_manifest_config_or_workflow_but_the_workspace_deny() {
    let configs = [
        ("Cargo.toml", "[workspace.lints.rust]\nunsafe_code = \"deny\"\n# unsafe_code noted\n"),
        ("crates/everything/Cargo.toml", "[lints.rust]\nunsafe_code = \"allow\"\n"),
        (".cargo/config.toml", "[build]\nrustflags = [\"-A\", \"unsafe_code\"]\n"),
        ("crates/icon/Cargo.toml", "unsafe_code = \"deny\"\n"),
        (".github/workflows/ci.yml", "env:\n  RUSTFLAGS: -Aunsafe_code\n"),
    ];
    let owned: Vec<(String, String)> =
        configs.iter().map(|&(path, text)| (path.to_owned(), text.to_owned())).collect();
    let mut findings = Vec::new();
    fence::check_configs(&owned, &mut findings);
    let found: Vec<String> = findings.iter().map(ToString::to_string).collect();
    let fence = "crates/everything/src/system/win32";
    let message = format!("the unsafe_code lint may only be set in {fence}");
    assert_eq!(
        found,
        [
            format!("crates/everything/Cargo.toml:2: {message}"),
            format!(".cargo/config.toml:2: {message}"),
            format!("crates/icon/Cargo.toml:1: {message}"),
            format!(".github/workflows/ci.yml:2: {message}"),
        ]
    );
}

#[test]
fn the_workspace_check_reads_every_manifest_config_and_workflow() {
    let root = tempfile::tempdir().expect("temporary folder");
    write_file(&root.path().join("crates/everything/src/main.rs"), b"fn main() {}\n");
    write_file(&root.path().join("crates/everything/build.rs"), b"fn main() {}\n");
    write_file(&root.path().join("crates/icon/src/lib.rs"), b"pub mod drawing;\n");
    write_file(&root.path().join("crates/icon/src/drawing.rs"), b"pub const SIDE: u32 = 32;\n");
    write_file(&root.path().join("xtask/src/main.rs"), b"fn main() {}\n");
    write_file(&root.path().join("Cargo.toml"), b"unsafe_code = \"deny\"\n");
    write_file(&root.path().join("crates/icon/Cargo.toml"), b"unsafe_code = \"allow\"\n");
    write_file(&root.path().join("xtask/Cargo.toml"), b"[package]\n");
    write_file(&root.path().join(".cargo/config.toml"), b"# -A unsafe_code\n");
    write_file(&root.path().join(".github/actions/a/action.yml"), b"x: -A unsafe_code\n");
    let found: Vec<String> =
        check(root.path()).expect("reads").iter().map(ToString::to_string).collect();
    let fence = "crates/everything/src/system/win32";
    let message = format!("the unsafe_code lint may only be set in {fence}");
    assert_eq!(
        found,
        [
            format!(".github/actions/a/action.yml:1: {message}"),
            format!("crates/icon/Cargo.toml:1: {message}"),
        ]
    );
}
