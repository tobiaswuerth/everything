mod failures;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use super::{
    Instrument, Task, environment_step, execute, main, parse, parse_environment, tests_step,
    toolchain_step,
};
use crate::config::COVERAGE_TOOLCHAIN;
use crate::runner::Step;
use crate::test_support::{FakeShell, executable, smoke_ready, write_file};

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
        ("crates/everything/build.rs", "fn main() {}\n"),
        ("crates/icon/src/lib.rs", "pub mod drawing;\n"),
        ("xtask/src/main.rs", "fn main() {}\n"),
    ] {
        write_file(&root.path().join(path), text.as_bytes());
    }
    root
}

fn release_build(root: &Path) {
    let exe = executable(&["KERNEL32.dll", "api-ms-win-core-synch-l1-2-0.dll"], &[], &[3, 14]);
    write_file(&root.join("target").join("release").join("everything.exe"), &exe);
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
    assert_eq!(parse(arguments(&["properties"])), Ok(Task::Properties));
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
    assert_eq!(names(&shell), ["run format", "run format other files", "run lint"]);
    assert_eq!(
        String::from_utf8_lossy(&out),
        "==> format\n==> format other files\n==> source checks\n==> lint\n"
    );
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
    assert_eq!(names(&shell), ["run format", "run format other files"]);
}

#[test]
fn the_gate_runs_every_check_then_coverage_then_the_package() {
    let root = workspace();
    release_build(root.path());
    let mut shell = smoke_ready()
        .output("coverage environment", "RUSTC_WRAPPER=llvm\n")
        .output("tracked files", "crates/everything/src/main.rs\0");
    assert_eq!(execute(Task::Gate, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    assert_eq!(
        names(&shell),
        [
            "run format",
            "run format other files",
            "run lint",
            "run unused dependencies",
            "run dependency policy",
            "run ci lint",
            "run ci security",
            "capture tracked files",
            "run secret scan",
            "run tests",
            "run coverage toolchain",
            "capture coverage environment",
            "run coverage clean",
            "run coverage build",
            "run coverage tests",
            "capture xtask help (instrumented)",
            "run coverage report",
            "capture branch coverage",
            "run release build",
        ]
    );
    assert!(root.path().join("target/gate/package/everything.exe").is_file());
    let secrets = root.path().join("target/gate/secrets");
    assert!(secrets.join("crates/everything/src/main.rs").is_file(), "tracked files are scanned");
    assert!(!secrets.join("xtask/src/main.rs").exists(), "untracked files are not");
}

#[test]
fn coverage_alone_runs_tests_smoke_and_report() {
    let root = workspace();
    let mut shell = smoke_ready();
    assert_eq!(execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    assert_eq!(names(&shell).first(), Some(&"run coverage toolchain"));
    assert_eq!(names(&shell).last(), Some(&"capture branch coverage"));
}

#[test]
fn a_failing_step_stops_the_gate() {
    let root = workspace();
    let mut shell = smoke_ready().failing("secret scan");
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(outcome, Err("secret scan failed".to_owned()));
    assert_eq!(names(&shell).last(), Some(&"run secret scan"));
}

#[test]
fn a_failing_instrumented_smoke_stops_before_the_report() {
    let root = workspace();
    let mut shell = smoke_ready().failing("smoke: --help");
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(outcome, Err("smoke: --help failed".to_owned()));
    assert_eq!(names(&shell).last(), Some(&"run coverage tests"));
}

#[test]
fn a_scratch_folder_that_cannot_be_reset_is_reported() {
    let root = workspace();
    fs::create_dir_all(root.path().join("target").join("gate")).expect("folder");
    drop(fs::File::create(root.path().join("target").join("gate").join("smoke")).expect("block"));
    let outcome = execute(Task::Smoke, &mut smoke_ready(), root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.contains("smoke")));
}

#[test]
fn a_missing_release_build_fails_the_package() {
    let root = workspace();
    let mut shell = smoke_ready();
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.starts_with("copy the release build")));
}

#[test]
fn a_release_build_that_needs_the_vc_redistributable_fails_the_package() {
    let root = workspace();
    let exe = root.path().join("target").join("release").join("everything.exe");
    write_file(&exe, &executable(&["KERNEL32.dll", "VCRUNTIME140.dll"], &["MSVCP140.dll"], &[14]));
    let mut shell = smoke_ready();
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(
        outcome,
        Err("the release build imports VCRUNTIME140.dll, MSVCP140.dll, which a clean Windows lacks; link the C runtime statically".to_owned())
    );
    assert_eq!(shell.calls().last().map(String::as_str), Some("run release build"));
    write_file(&exe, b"not an executable");
    let broken = execute(Task::Gate, &mut smoke_ready(), root.path(), &mut Vec::new());
    assert_eq!(broken, Err("the release build: not a Windows executable".to_owned()));
}

#[test]
fn smoke_builds_and_drives_the_debug_app() {
    let root = workspace();
    let mut shell = smoke_ready();
    assert_eq!(execute(Task::Smoke, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    assert_eq!(shell.calls().first().map(String::as_str), Some("run build"));
    assert!(shell.calls().contains(&"launch smoke: window".to_owned()));
}

#[test]
fn an_unusable_target_folder_is_reported() {
    let root = workspace();
    drop(fs::File::create(root.path().join("target")).expect("block target"));
    let outcome = execute(Task::Smoke, &mut smoke_ready(), root.path(), &mut Vec::new());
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
    let mut shell = smoke_ready();
    assert_eq!(execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new()), Ok(()));
    let tag = fs::read_to_string(root.path().join("target/coverage/CACHEDIR.TAG")).expect("tag");
    assert!(tag.starts_with("Signature: 8a477f597d28d172789f06886806bc55"), "{tag}");
}

#[test]
fn a_coverage_folder_that_cannot_be_marked_stops_coverage() {
    let root = workspace();
    fs::create_dir_all(root.path().join("target")).expect("target");
    write_file(&root.path().join("target/coverage"), b"");
    let mut shell = smoke_ready();
    let outcome = execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.contains("coverage")), "a clear error");
    let started = ["run coverage toolchain", "capture coverage environment"];
    assert_eq!(names(&shell), started, "nothing is cleaned or built");
}

#[test]
fn tests_see_a_user_profile_that_nobody_can_create() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace");
    let blocked = workspace.join("Cargo.toml").join("home");
    for key in ["APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME"] {
        let value = env::var_os(key).map(PathBuf::from).expect("set by the nextest setup script");
        assert!(value.starts_with(&blocked), "{key} = {}", value.display());
        assert!(fs::create_dir_all(&value).is_err(), "{key} can be created");
    }
}

#[test]
fn properties_run_the_tests_with_a_fresh_seed_each_time() {
    let root = workspace();
    let run = || {
        let mut shell = FakeShell::default();
        let mut out = Vec::new();
        assert_eq!(execute(Task::Properties, &mut shell, root.path(), &mut out), Ok(()));
        assert_eq!(names(&shell), ["run tests"]);
        let text = String::from_utf8(out).expect("text");
        let seed = text.trim().rsplit_once('=').expect("the seed is printed").1.to_owned();
        assert!(seed.parse::<u64>().is_ok(), "{text}");
        seed
    };
    assert_ne!(run(), run());
    let expected = Step::new("tests", "cargo", &["nextest", "run", "--workspace", "--locked"])
        .with_env("PROPTEST_RNG_SEED", "42")
        .with_env("PROPTEST_DISABLE_FAILURE_PERSISTENCE", "1");
    assert_eq!(tests_step("tests", "42"), expected);
}

#[test]
fn a_release_build_without_an_icon_for_explorer_fails_the_package() {
    let root = workspace();
    let exe = root.path().join("target").join("release").join("everything.exe");
    write_file(&exe, &executable(&["KERNEL32.dll"], &[], &[3]));
    let mut shell = smoke_ready();
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(
        outcome,
        Err("the release build has no icon for Explorer; the build script links it".to_owned())
    );
    let mut stray = executable(&["KERNEL32.dll"], &[], &[3, 14]);
    stray[217] = 0x70;
    write_file(&exe, &stray);
    let mut again = smoke_ready();
    let unparsed = execute(Task::Gate, &mut again, root.path(), &mut Vec::new());
    assert_eq!(
        unparsed,
        Err("the release build: the address 0x7000 lies in no section".to_owned())
    );
}

#[test]
fn coverage_runs_on_the_pinned_nightly_and_counts_branches() {
    let install = ["toolchain", "install", COVERAGE_TOOLCHAIN, "--profile", "minimal"];
    let args: Vec<&str> = install.into_iter().chain(["--component", "llvm-tools"]).collect();
    assert_eq!(toolchain_step(), Step::new("coverage toolchain", "rustup", &args));
    let environment =
        Step::new("coverage environment", "cargo", &["llvm-cov", "show-env", "--branch"])
            .with_env("CARGO_TARGET_DIR", "target")
            .with_env("RUSTUP_TOOLCHAIN", COVERAGE_TOOLCHAIN);
    assert_eq!(environment_step("target"), environment);
    let instrument = Instrument {
        environment: vec![("A".to_owned(), "b".to_owned())],
        target: "target".to_owned(),
    };
    let wrapped = Step::new("build", "cargo", &["build"])
        .with_env("CARGO_TARGET_DIR", "target")
        .with_env("RUSTUP_TOOLCHAIN", COVERAGE_TOOLCHAIN)
        .with_env("A", "b");
    assert_eq!(instrument.wrap(Step::new("build", "cargo", &["build"])), wrapped);
}

#[test]
fn a_branch_side_never_taken_fails_coverage() {
    let root = workspace();
    let report = "SF:src.rs\nBRDA:3,0,0,1\nBRDA:3,0,1,0\nend_of_record\n";
    let mut shell = smoke_ready().output("branch coverage", report);
    let outcome = execute(Task::Coverage, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(outcome, Err("1 of 2 branch sides were never taken:\n  src.rs:3".to_owned()));
}
