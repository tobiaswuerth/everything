use super::{findings, one};

const DOMAIN: &str = "crates/everything/src/domain/a.rs";

fn messages(path: &str, text: &str) -> Vec<String> {
    one(path, text).into_iter().map(|finding| finding.replace(path, "")).collect()
}

#[test]
fn paths_inside_macro_bodies_are_checked() {
    let text = "fn f(out: &mut String, v: u8) {
    assert!(std::fs::metadata(\"x\").is_ok(), \"{}\", std::env::args().count());
    let _ = write!(out, \"{}\", crate::ui::Name);
    let _ = matches!(v, crate::system::Kind::A | super::Other);
    let _ = format!(\"{}\", toml::to_string(&v));
    let _ = m!(Wrapper { inner: crate::cli::Start });
    assert!(v > 0 && 0 < ::std::process::id());
}
macro_rules! m { ($x:expr) => { $crate::app::run($x) }; }
macro_rules! n { () => { use crate::{cli::{args, run}, domain::b}; }; }
";
    assert_eq!(
        messages(DOMAIN, text),
        [
            ":2: the domain layer does no I/O, but uses std::env::args",
            ":2: the domain layer does no I/O, but uses std::fs::metadata",
            ":3: the domain layer must not depend on ui",
            ":4: the domain layer must not depend on system",
            ":5: toml may only be used in crates/everything/src/system/store",
            ":6: the domain layer must not depend on cli",
            ":7: the domain layer does no I/O, but uses std::process::id",
            ":9: the domain layer must not depend on app",
            ":10: the domain layer must not depend on cli",
        ]
    );
    assert_eq!(
        messages(
            DOMAIN,
            "fn g(toml: u8) -> bool { assert!(toml > 1); matches!(toml, 1) && a::b }\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn the_domain_layer_reads_no_os_specific_api_and_no_clock() {
    let text = "use std::os::windows::fs::MetadataExt;
fn f(start: std::time::Instant) -> u64 {
    let _now = Instant::now();
    let _wall = std::time::SystemTime::now();
    let _ = start.elapsed();
    let _ = Instant::elapsed(&start);
    let _ = start.checked_add(core::time::Duration::ZERO).is_some().clone();
    0
}
";
    assert_eq!(
        messages(DOMAIN, text),
        [
            ":1: the domain layer does no I/O, but uses std::os::windows::fs::MetadataExt",
            ":3: the domain layer does no I/O, but uses Instant::now",
            ":4: the domain layer does no I/O, but uses std::time::SystemTime::now",
            ":5: the domain layer does no I/O, but reads the clock: elapsed",
            ":6: the domain layer does no I/O, but uses Instant::elapsed",
        ]
    );
    assert_eq!(one("crates/everything/src/system/a.rs", text), Vec::<String>::new());
}

#[test]
fn modules_of_one_layer_must_not_form_a_cycle() {
    let found = findings(&[
        ("crates/everything/src/domain.rs", "pub(crate) use self::a::A;\nuse self::b::B;\n"),
        ("crates/everything/src/domain/a.rs", "use super::Shared;\nuse super::b::B;\n"),
        ("crates/everything/src/domain/a/tests.rs", "use crate::domain::c::C;\n"),
        ("crates/everything/src/domain/b.rs", "fn f() {\n    let _ = super::c::C;\n}\n"),
        ("crates/everything/src/domain/c.rs", "use crate::domain::a::inner::A;\n"),
        ("crates/everything/src/domain/c/tests.rs", "use super::super::b::B;\n"),
        ("crates/everything/src/domain/d.rs", "use super::a::A;\nuse crate::domain::e::E;\n"),
        ("crates/everything/src/domain/e.rs", "use super::d::D;\n"),
        ("crates/everything/src/domain/f.rs", "use super::a::A;\n"),
        ("crates/everything/src/domain/g.rs", "use crate::system::h::H;\n"),
        ("crates/everything/src/system/h.rs", "use crate::domain::g::G;\n"),
        ("crates/everything/src/test_support/i.rs", "use super::j::J;\n"),
        ("crates/everything/src/test_support/j.rs", "use super::i::I;\n"),
        ("crates/everything/src/system/f.rs", "use crate::domain::a::A;\nuse super::g::G;\n"),
        ("crates/everything/src/system/g.rs", "use crate::system::f::F;\n"),
    ]);
    assert_eq!(
        found,
        [
            "crates/everything/src/domain/a.rs:2: the modules domain::a, domain::b, domain::c depend on each other in a cycle; break it",
            "crates/everything/src/domain/d.rs:2: the modules domain::d, domain::e depend on each other in a cycle; break it",
            "crates/everything/src/domain/g.rs:1: the domain layer must not depend on system",
            "crates/everything/src/system/f.rs:2: the modules system::f, system::g depend on each other in a cycle; break it",
        ]
    );
}

#[test]
fn only_files_below_the_layered_root_are_held_to_the_layers() {
    let text = "use super::a;\nuse self::b;\nuse std::fs;\n";
    assert_eq!(one("xtask/src/a.rs", text), Vec::<String>::new());
    assert_eq!(one("crates/everything/srcdomain/a.rs", text), Vec::<String>::new());
    let own = "use crate::{self};\n";
    assert_eq!(one("crates/everything/src/system/a.rs", own), Vec::<String>::new());
}

#[test]
fn a_group_after_a_path_separator_is_a_path_of_its_own() {
    let text = "fn f() { m!(crate::ui::(std::fs::read)); }\n";
    assert_eq!(
        messages(DOMAIN, text),
        [
            ":1: the domain layer does no I/O, but uses std::fs::read",
            ":1: the domain layer must not depend on ui",
        ]
    );
}
