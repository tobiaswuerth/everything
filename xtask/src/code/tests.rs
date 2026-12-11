mod arch;
mod dupes;
mod fence;
mod metrics;

use super::{Source, check, check_sources};
use crate::test_support::write_file;

pub(super) fn findings(files: &[(&str, &str)]) -> Vec<String> {
    let sources: Vec<Source> =
        files.iter().map(|&(path, text)| Source::parse(path, text).expect("parses")).collect();
    check_sources(&sources).iter().map(ToString::to_string).collect()
}

pub(super) fn one(path: &str, text: &str) -> Vec<String> {
    findings(&[(path, text)])
}

pub(super) fn repeated(line: &str, count: usize) -> String {
    (0..count).map(|index| line.replace('#', &index.to_string())).collect::<Vec<_>>().concat()
}

#[test]
fn small_clean_code_has_no_findings() {
    assert_eq!(
        one("xtask/src/a.rs", "fn small(a: u8) -> u8 { a + a * a }\n"),
        Vec::<String>::new()
    );
    let source = Source::parse("xtask/src/a.rs", "").expect("parses");
    assert_eq!(format!("{source:?}"), "Source(xtask/src/a.rs)");
}

#[test]
fn long_modules_are_reported() {
    let text = repeated("const C#: u8 = #;\n", 401);
    assert_eq!(
        one("xtask/src/a.rs", &text),
        ["xtask/src/a.rs:1: the module has 401 lines, the limit is 400"]
    );
}

#[test]
fn function_limits_cover_parameters_statements_and_complexity() {
    let many_parameters = "fn wide(&self, a: u8, b: u8, c: u8, d: u8, e: u8, f: u8) {}";
    let many_statements = format!("fn tall() {{ {} }}", repeated("let _v# = #;", 51));
    let branches = "fn twisty(a: bool, b: Option<u8>) -> Option<u8> {
        if a && a || a { }
        while a { }
        for _x in 0..1 { }
        let Some(_y) = b else { return None };
        let _z = b?;
        match b { Some(1) => {}, Some(2) => {}, _ => {} }
        if a { } else if a { }
        None
    }";
    let found =
        one("xtask/src/a.rs", &format!("{many_parameters}\n{many_statements}\n{branches}\n"));
    assert_eq!(
        found,
        [
            "xtask/src/a.rs:1: wide has parameters 6, the limit is 5",
            "xtask/src/a.rs:2: tall has statements 51, the limit is 50",
            "xtask/src/a.rs:3: twisty has cyclomatic complexity 12, the limit is 10",
        ]
    );
}

#[test]
fn nested_functions_and_trait_defaults_are_measured_on_their_own() {
    let inner = repeated("if a# {} ", 6);
    let outer = repeated("if b# {} ", 6);
    let default = repeated("if c# {} ", 12);
    let text = format!(
        "fn outer() {{ fn inner() {{ {inner} }} {outer} }}\ntrait T {{ fn d() {{ {default} }} fn r(); }}\n"
    );
    let found = one("xtask/src/a.rs", &text);
    assert_eq!(found, ["xtask/src/a.rs:2: d has cyclomatic complexity 13, the limit is 10"]);
}

#[test]
fn types_with_too_many_methods_are_reported_across_impl_blocks() {
    let first = format!("struct S;\nimpl S {{ {} }}\n", repeated("fn a#(&self) {}", 6));
    let second = format!(
        "impl S {{ {} }}\nimpl Clone for S {{ fn clone(&self) -> Self {{ S }} }}\n",
        repeated("fn b#(&self) {}", 4)
    );
    let found = findings(&[("xtask/src/a.rs", &first), ("xtask/src/b.rs", &second)]);
    assert_eq!(found, ["xtask/src/a.rs:2: S has 11 methods, the limit is 10"]);
}

#[test]
fn renamed_copies_of_a_function_are_duplicates() {
    let body = "(a: u8) -> u8 { let b = a; let c = b; let d = c; d }";
    let found = findings(&[
        ("xtask/src/a.rs", &format!("fn one{body}\n")),
        ("xtask/src/b.rs", &format!("struct S;\nimpl S {{ fn two{body} }}\n")),
    ]);
    assert_eq!(found, ["xtask/src/b.rs:2: duplicates the code at xtask/src/a.rs:1; extract it"]);
    assert_eq!(
        one("xtask/src/a.rs", "fn one(a: u8) -> u8 { a }\nfn two(a: u8) -> u8 { a }\n"),
        Vec::<String>::new()
    );
}

#[test]
fn repeated_statement_runs_are_duplicates() {
    let run = repeated("call(#);\n", 6);
    let text = format!("fn first() {{\n{run}}}\nfn second(x: u8) {{\nlet _y = x;\n{run}}}\n");
    let found = one("xtask/src/a.rs", &text);
    assert_eq!(found, ["xtask/src/a.rs:11: duplicates the code at xtask/src/a.rs:2; extract it"]);
}

#[test]
fn the_domain_layer_does_no_io() {
    let text = "use std::{fs::{self, File}, io as stdio};\nuse std::collections::*;\nfn f() { std::process::exit(0) }\n";
    assert_eq!(
        one("crates/everything/src/domain/a.rs", text),
        [
            "crates/everything/src/domain/a.rs:1: the domain layer does no I/O, but uses std::fs",
            "crates/everything/src/domain/a.rs:1: the domain layer does no I/O, but uses std::fs::File",
            "crates/everything/src/domain/a.rs:1: the domain layer does no I/O, but uses std::io",
            "crates/everything/src/domain/a.rs:3: the domain layer does no I/O, but uses std::process::exit",
        ]
    );
    assert_eq!(one("crates/everything/src/system/a.rs", text), Vec::<String>::new());
}

#[test]
fn layers_depend_only_on_lower_layers() {
    let text = "use crate::app::controller;\nuse crate::system::scan;\nuse crate::domain::index;\nuse crate::test_support::tree;\nuse crate::ui::table;\nuse crate::cli::args;\n";
    let found = |path: &str| {
        one(path, text).into_iter().map(|finding| finding.replace(path, "")).collect::<Vec<_>>()
    };
    assert_eq!(
        found("crates/everything/src/domain.rs"),
        [
            ":1: the domain layer must not depend on app",
            ":2: the domain layer must not depend on system",
            ":5: the domain layer must not depend on ui",
            ":6: the domain layer must not depend on cli",
        ]
    );
    assert_eq!(
        found("crates/everything/src/system/scan/tests.rs"),
        [
            ":1: the system layer must not depend on app",
            ":5: the system layer must not depend on ui",
            ":6: the system layer must not depend on cli",
        ]
    );
    assert_eq!(
        found("crates/everything/src/app/controller.rs"),
        [":5: the app layer must not depend on ui", ":6: the app layer must not depend on cli"]
    );
    assert_eq!(
        found("crates/everything/src/ui/table.rs"),
        [":6: the ui layer must not depend on cli"]
    );
    assert_eq!(
        found("crates/everything/src/cli.rs"),
        [":1: the cli layer must not depend on app", ":3: the cli layer must not depend on domain"]
    );
    assert_eq!(found("crates/everything/src/main.rs"), Vec::<String>::new());
}

#[test]
fn relative_paths_are_held_to_the_same_layers() {
    let text = "use super::super::super::app::x;\nuse super::admitted;\nfn f() { let _v = super::super::super::ui::y(); }\nuse self::inner::z;\nuse super::super::super::super::beyond;\n";
    assert_eq!(
        one("crates/everything/src/system/scan/relist.rs", text),
        [
            "crates/everything/src/system/scan/relist.rs:1: the system layer must not depend on app",
            "crates/everything/src/system/scan/relist.rs:3: the system layer must not depend on ui",
        ]
    );
    assert_eq!(one("crates/everything/src/main.rs", "use self::app::run;\n"), Vec::<String>::new());
    assert_eq!(
        one("crates/everything/src/domain.rs", "use super::system::scan;\n"),
        ["crates/everything/src/domain.rs:1: the domain layer must not depend on system"]
    );
}

#[test]
fn modules_live_in_their_own_files() {
    let text = "mod declared;\nmod inline {\n    fn f() {}\n}\n#[cfg(test)]\nmod tests {}\n";
    assert_eq!(
        one("xtask/src/a.rs", text),
        [
            "xtask/src/a.rs:2: the module inline is written inline; give it a file of its own",
            "xtask/src/a.rs:6: the module tests is written inline; give it a file of its own",
        ]
    );
}

#[test]
fn contained_libraries_stay_in_their_owning_module() {
    let text = "use eframe::egui as gui;\nfn f() { let _t = toml::from_str::<u8>(\"\"); }\n";
    assert_eq!(
        one("crates/everything/src/app/controller.rs", text),
        [
            "crates/everything/src/app/controller.rs:1: eframe may only be used in crates/everything/src/ui",
            "crates/everything/src/app/controller.rs:2: toml may only be used in crates/everything/src/system/store",
        ]
    );
    assert_eq!(one("crates/everything/src/ui.rs", "use eframe::egui;\n"), Vec::<String>::new());
    assert_eq!(
        one("crates/everything/src/ui/tests.rs", "use eframe::egui;\n"),
        Vec::<String>::new()
    );
    assert_eq!(one("crates/everything/src/uix.rs", "use eframe::egui;\n").len(), 1);
    let local = "fn f(toml: u8) -> u8 {\n    toml\n}\n";
    assert_eq!(one("crates/everything/src/app/controller.rs", local), Vec::<String>::new());
    assert_eq!(one("crates/everything/src/app/controller.rs", "use toml;\n").len(), 1);
}

#[test]
fn the_workspace_is_read_recursively_and_bad_files_are_errors() {
    let root = tempfile::tempdir().expect("temporary folder");
    write_file(&root.path().join("crates/everything/src/domain/a.rs"), b"use std::fs;\n");
    write_file(&root.path().join("crates/everything/src/notes.txt"), b"not rust");
    write_file(&root.path().join("xtask/src/main.rs"), b"fn main() {}\n");
    write_file(&root.path().join("crates/icon/src/lib.rs"), b"pub mod drawing;\n");
    let script = b"fn main() {\n    unsafe { f() }\n}\n";
    write_file(&root.path().join("crates/everything/build.rs"), script);
    let found: Vec<String> =
        check(root.path()).expect("reads").iter().map(ToString::to_string).collect();
    assert_eq!(
        found,
        [
            "crates/everything/build.rs:2: unsafe code belongs in crates/everything/src/system/win32",
            "crates/everything/src/domain/a.rs:1: the domain layer does no I/O, but uses std::fs"
        ]
    );
    let drawing = root.path().join("crates/icon/src/drawing.rs");
    write_file(&drawing, b"fn (");
    assert!(
        check(root.path()).is_err_and(|error| error.starts_with("crates/icon/src/drawing.rs: "))
    );
    write_file(&drawing, b"pub const SIDE: u32 = 32;\n");
    write_file(&root.path().join("xtask/src/broken.rs"), b"fn (");
    assert!(check(root.path()).is_err_and(|error| error.starts_with("xtask/src/broken.rs: ")));
    drop(check(&root.path().join("missing")).expect_err("no such folder"));
}

#[test]
fn problems_in_nested_folders_and_unreadable_files_are_errors() {
    let root = tempfile::tempdir().expect("temporary folder");
    write_file(&root.path().join("crates/everything/src/main.rs"), b"fn main() {}\n");
    write_file(&root.path().join("crates/everything/build.rs"), b"fn main() {}\n");
    write_file(&root.path().join("crates/icon/src/lib.rs"), b"pub mod drawing;\n");
    write_file(&root.path().join("xtask/src/main.rs"), b"fn main() {}\n");
    let nested = root.path().join("xtask/src/deep/deeper/broken.rs");
    write_file(&nested, b"fn (");
    assert!(
        check(root.path())
            .is_err_and(|error| error.starts_with("xtask/src/deep/deeper/broken.rs: "))
    );
    write_file(&nested, b"\xff\xfe not text");
    assert!(
        check(root.path())
            .is_err_and(|error| error.contains("broken.rs") && error.contains("UTF-8"))
    );
}

#[test]
fn code_exactly_at_every_limit_passes() {
    let at_limit = format!(
        "struct S;\nimpl S {{ {} }}\nfn edge(a: u8, b: u8, c: u8, d: u8, e: u8) {{ {} }}\nfn branchy(x: bool) {{ {} }}\n",
        repeated("fn m#(&self) {}", 10),
        repeated("let _v# = #;", 50),
        repeated("if x# {} ", 9),
    );
    let padding = repeated("\n", 400_usize.saturating_sub(at_limit.lines().count()));
    let text = format!("{at_limit}{padding}");
    assert_eq!(text.lines().count(), 400);
    assert_eq!(one("xtask/src/a.rs", &text), Vec::<String>::new());
}

#[test]
fn methods_inside_impl_blocks_are_measured() {
    let text =
        "struct S;\nimpl S {\n    fn wide(&self, a: u8, b: u8, c: u8, d: u8, e: u8, f: u8) {}\n}\n";
    assert_eq!(
        one("xtask/src/a.rs", text),
        ["xtask/src/a.rs:3: wide has parameters 6, the limit is 5"]
    );
}
