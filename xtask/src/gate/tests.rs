use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use super::{Task, execute, main, parse, parse_environment};
use crate::test_support::{FakeShell, write_file};

struct BrokenWriter;

impl Write for BrokenWriter {
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("closed"))
    }
}

fn arguments(values: &[&str]) -> Vec<String> {
    values.iter().map(|&value| value.to_owned()).collect()
}

fn workspace() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("temporary folder");
    for (path, text) in [
        ("crates/everything/src/main.rs", "fn main() {}\n"),
        ("xtask/src/main.rs", "fn main() {}\n"),
    ] {
        write_file(&root.path().join(path), text.as_bytes());
    }
    root
}

fn release_build(root: &Path) {
    write_file(&root.join("target").join("release").join("everything.exe"), b"");
}

fn names(shell: &FakeShell) -> Vec<&str> {
    shell
        .calls()
        .iter()
        .map(String::as_str)
        .filter(|call| !call.contains("smoke") && *call != "close")
        .collect()
}

#[test]
fn tasks_are_parsed_by_name() {
    assert_eq!(parse(arguments(&["gate"])), Ok(Task::Gate));
    assert_eq!(parse(arguments(&["check"])), Ok(Task::Check));
    assert_eq!(parse(arguments(&["coverage"])), Ok(Task::Coverage));
    assert_eq!(parse(arguments(&["smoke"])), Ok(Task::Smoke));
    assert_eq!(parse(arguments(&[])), Ok(Task::Help));
    assert_eq!(parse(arguments(&["-h"])), Ok(Task::Help));
    assert!(
        parse(arguments(&["ship"])).is_err_and(|error| error.starts_with("unknown task: ship"))
    );
    assert_eq!(parse(arguments(&["gate", "now"])), Err("unexpected argument: now".to_owned()));
}

#[test]
fn coverage_environment_lines_become_pairs() {
    let listing = "A=1\nB=\"two words\"\nC='x=y'\nnot a pair\n";
    assert_eq!(
        parse_environment(listing),
        [
            ("A".to_owned(), "1".to_owned()),
            ("B".to_owned(), "two words".to_owned()),
            ("C".to_owned(), "x=y".to_owned())
        ]
    );
}

#[test]
fn help_succeeds_and_unknown_tasks_fail_with_a_message() {
    let root = workspace();
    let mut out = Vec::new();
    let code = main(arguments(&["help"]), &mut FakeShell::default(), root.path(), &mut out);
    assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::SUCCESS));
    assert!(String::from_utf8_lossy(&out).starts_with("Usage: cargo xtask <task>"));
    let mut errors = Vec::new();
    let failed = main(arguments(&["ship"]), &mut FakeShell::default(), root.path(), &mut errors);
    assert_eq!(format!("{failed:?}"), format!("{:?}", ExitCode::FAILURE));
    assert!(String::from_utf8_lossy(&errors).starts_with("error: unknown task: ship"));
    let silent =
        main(arguments(&["ship"]), &mut FakeShell::default(), root.path(), &mut BrokenWriter);
    assert_eq!(format!("{silent:?}"), format!("{:?}", ExitCode::from(2)));
}

#[test]
fn check_runs_format_source_checks_and_lint_in_order() {
    let root = workspace();
    let mut shell = FakeShell::default();
    let mut out = Vec::new();
    assert_eq!(execute(Task::Check, &mut shell, root.path(), &mut out), Ok(()));
    assert_eq!(names(&shell), ["run format", "run lint"]);
    assert_eq!(String::from_utf8_lossy(&out), "==> format\n==> source checks\n==> lint\n");
}

#[test]
fn source_findings_stop_the_check_before_lint() {
    let root = workspace();
    let mut file =
        fs::File::create(root.path().join("crates/everything/src/main.rs")).expect("open");
    file.write_all(b"fn a(b: u8, c: u8, d: u8, e: u8, f: u8, g: u8) {}\n").expect("write");
    let mut shell = FakeShell::default();
    let outcome = execute(Task::Check, &mut shell, root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| {
        error.starts_with(
            "source checks failed:\ncrates/everything/src/main.rs:1: a has parameters 6",
        )
    }));
    assert_eq!(names(&shell), ["run format"]);
}

#[test]
fn the_gate_runs_every_check_then_coverage_then_the_package() {
    let root = workspace();
    release_build(root.path());
    let mut shell = FakeShell::smoke_ready().output("coverage environment", "RUSTC_WRAPPER=llvm\n");
    assert_eq!(execute(Task::Gate, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    assert_eq!(
        names(&shell),
        [
            "run format",
            "run lint",
            "run unused dependencies",
            "run dependency policy",
            "run ci lint",
            "run ci security",
            "run secret scan",
            "capture coverage environment",
            "run coverage clean",
            "run coverage build",
            "run tests",
            "capture xtask help (instrumented)",
            "run coverage report",
            "run release build",
        ]
    );
    assert!(root.path().join("target/gate/package/everything.exe").is_file());
    assert!(root.path().join("target/gate/home").is_dir());
}

#[test]
fn coverage_alone_runs_tests_smoke_and_report() {
    let root = workspace();
    let mut shell = FakeShell::smoke_ready();
    assert_eq!(execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    assert_eq!(names(&shell).first(), Some(&"capture coverage environment"));
    assert_eq!(names(&shell).last(), Some(&"run coverage report"));
}

#[test]
fn a_failing_step_stops_the_gate() {
    let root = workspace();
    let mut shell = FakeShell::smoke_ready().failing("secret scan");
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(outcome, Err("secret scan failed".to_owned()));
    assert_eq!(names(&shell).last(), Some(&"run secret scan"));
}

#[test]
fn a_failing_instrumented_smoke_stops_before_the_report() {
    let root = workspace();
    let mut shell = FakeShell::smoke_ready().failing("smoke: --help");
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(outcome, Err("smoke: --help failed".to_owned()));
    assert_eq!(names(&shell).last(), Some(&"run tests"));
}

#[test]
fn a_scratch_folder_that_cannot_be_reset_is_reported() {
    let root = workspace();
    fs::create_dir_all(root.path().join("target").join("gate")).expect("folder");
    drop(fs::File::create(root.path().join("target").join("gate").join("smoke")).expect("block"));
    let outcome = execute(Task::Smoke, &mut FakeShell::smoke_ready(), root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.contains("smoke")));
}

#[test]
fn a_missing_release_build_fails_the_package() {
    let root = workspace();
    let mut shell = FakeShell::smoke_ready();
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.starts_with("copy the release build")));
}

#[test]
fn smoke_builds_and_drives_the_debug_app() {
    let root = workspace();
    let mut shell = FakeShell::smoke_ready();
    assert_eq!(execute(Task::Smoke, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    assert_eq!(shell.calls().first().map(String::as_str), Some("run build"));
    assert!(shell.calls().contains(&"launch smoke: window".to_owned()));
}

#[test]
fn an_unusable_target_folder_is_reported() {
    let root = workspace();
    drop(fs::File::create(root.path().join("target")).expect("block target"));
    let outcome = execute(Task::Smoke, &mut FakeShell::smoke_ready(), root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.contains("target")));
}

#[test]
fn a_closed_output_is_an_error() {
    let root = workspace();
    BrokenWriter.flush().expect("flushing does nothing");
    let outcome = execute(Task::Help, &mut FakeShell::default(), root.path(), &mut BrokenWriter);
    assert_eq!(outcome, Err("closed".to_owned()));
    let checked = execute(Task::Check, &mut FakeShell::default(), root.path(), &mut BrokenWriter);
    assert_eq!(checked, Err("closed".to_owned()));
}

#[test]
fn the_coverage_folder_is_marked_as_a_cache_so_stale_binaries_can_be_cleaned() {
    let root = workspace();
    let mut shell = FakeShell::smoke_ready();
    assert_eq!(execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    let tag = fs::read_to_string(root.path().join("target/coverage/CACHEDIR.TAG")).expect("tag");
    assert!(tag.starts_with("Signature: 8a477f597d28d172789f06886806bc55"), "{tag}");
}

#[test]
fn a_coverage_folder_that_cannot_be_marked_stops_coverage() {
    let root = workspace();
    fs::create_dir_all(root.path().join("target")).expect("target");
    write_file(&root.path().join("target/coverage"), b"");
    let mut shell = FakeShell::smoke_ready();
    let outcome = execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.contains("coverage")), "a clear error");
    assert_eq!(names(&shell), ["capture coverage environment"], "nothing is cleaned or built");
}
