use std::fs;
use std::path::Path;

use super::run;
use crate::test_support::{FakeShell, lingering, second_start, smoke_ready};

fn smoke(shell: &mut FakeShell) -> (Result<(), String>, tempfile::TempDir) {
    let workspace = tempfile::tempdir().expect("temporary folder");
    let outcome = run(shell, Path::new("C:\\bin\\everything.exe"), workspace.path(), &|step| step);
    (outcome, workspace)
}

#[test]
fn a_healthy_app_passes_every_check_and_closes_cleanly() {
    let mut shell = smoke_ready();
    let (outcome, workspace) = smoke(&mut shell);
    assert_eq!(outcome, Ok(()));
    assert_eq!(
        shell.calls(),
        [
            "capture smoke: --version",
            "capture smoke: --help",
            "capture smoke: unknown argument",
            "capture smoke: no APPDATA",
            "launch smoke: window",
            "launch smoke: second start",
            "close",
            "close",
            "close",
        ]
    );
    let settings = workspace.path().join("home").join("everything-index").join("settings.toml");
    assert!(
        workspace.path().join("home").join("everything-index").join(".everything-index").is_file()
    );
    let text = fs::read_to_string(settings).expect("settings written");
    assert!(text.starts_with("roots = ['") && text.contains("data"), "{text}");
    assert!(workspace.path().join("data").join("docs").join("report.txt").is_file());
}

#[test]
fn wrong_command_line_behaviour_fails_the_smoke() {
    let cases = [
        (smoke_ready().output("smoke: --version", "everything 9\n"), "--version printed"),
        (smoke_ready().output("smoke: --help", "nope"), "--help printed"),
        (
            smoke_ready().output("smoke: --version", "x").failing("smoke: --version"),
            "smoke: --version failed",
        ),
    ];
    for (mut shell, expected) in cases {
        let (outcome, _workspace) = smoke(&mut shell);
        assert!(outcome.as_ref().is_err_and(|error| error.contains(expected)), "{outcome:?}");
    }
}

fn answering() -> FakeShell {
    FakeShell::default()
        .output("smoke: --version", &format!("everything {}\n", env!("CARGO_PKG_VERSION")))
        .output("smoke: --help", "Usage: everything")
}

#[test]
fn arguments_that_must_fail_but_succeed_fail_the_smoke() {
    let (outcome, _workspace) = smoke(&mut answering());
    assert_eq!(outcome, Err("an unknown argument must fail".to_owned()));
    let (second, _other) = smoke(&mut answering().failing("smoke: unknown argument"));
    assert_eq!(second, Err("starting without APPDATA must fail".to_owned()));
}

#[test]
fn window_failures_are_reported_and_the_app_is_stopped() {
    let cases = [
        (
            smoke_ready().window(usize::MAX, None, Some(3_i32)),
            "exited with code 3 before showing a window",
        ),
        (smoke_ready().window(usize::MAX, None, None), "did not close when asked"),
        (
            smoke_ready().window(usize::MAX, None, Some(0_i32)),
            "exited with code 0 before showing a window",
        ),
        (smoke_ready().window(0, Some(5_i32), None), "closed with exit code 5"),
        (smoke_ready().window(0, None, None), "did not close when asked"),
        (smoke_ready().failing("smoke: window"), "smoke: window failed"),
    ];
    for (mut shell, expected) in cases {
        let (outcome, _workspace) = smoke(&mut shell);
        assert!(outcome.as_ref().is_err_and(|error| error.contains(expected)), "{outcome:?}");
    }
}

#[test]
fn an_app_that_exits_after_its_window_is_gone_passes() {
    let mut shell = lingering(smoke_ready().window(0, Some(0_i32), None));
    let (outcome, _workspace) = smoke(&mut shell);
    assert_eq!(outcome, Ok(()));
}

#[test]
fn a_window_that_never_closes_is_asked_repeatedly_then_killed() {
    for close_after in [usize::MAX, 0] {
        let mut shell = smoke_ready().window(close_after, None, None);
        let (_outcome, _workspace) = smoke(&mut shell);
        assert_eq!(shell.calls().last().map(String::as_str), Some("kill"));
        assert_eq!(shell.calls().iter().filter(|call| *call == "close").count(), 60);
    }
}

#[test]
fn an_unwritable_workspace_is_reported() {
    let workspace = tempfile::tempdir().expect("temporary folder");
    let blocked = workspace.path().join("file");
    drop(fs::File::create(&blocked).expect("create"));
    let mut shell = smoke_ready();
    let outcome = run(&mut shell, Path::new("everything.exe"), &blocked, &|step| step);
    assert!(outcome.is_err_and(|error| error.starts_with("could not prepare the smoke fixture")));
}

#[test]
fn of_two_starts_for_one_data_folder_one_must_leave_at_once() {
    let cases = [
        (second_start(smoke_ready(), None), "both kept running", 2),
        (
            second_start(smoke_ready(), Some(2_i32)),
            "a start for the same data folder exited with code 2",
            1,
        ),
        (smoke_ready().failing("smoke: second start"), "smoke: second start failed", 1),
    ];
    for (mut shell, expected, kills) in cases {
        let (outcome, _workspace) = smoke(&mut shell);
        assert!(outcome.as_ref().is_err_and(|error| error.contains(expected)), "{outcome:?}");
        assert_eq!(
            shell.calls().iter().filter(|call| *call == "kill").count(),
            kills,
            "{expected}"
        );
        assert!(!shell.calls().contains(&"close".to_owned()), "{expected}");
    }
}

#[test]
fn every_fixture_file_that_cannot_be_made_is_reported() {
    let blockers = [
        ("data", false),
        ("data/docs/report.txt", true),
        ("home/everything-index/.everything-index", true),
        ("home/everything-index/settings.toml", true),
    ];
    for (blocker, folder) in blockers {
        let workspace = tempfile::tempdir().expect("temporary folder");
        let path = workspace.path().join(blocker);
        if folder {
            fs::create_dir_all(&path).expect("a folder where the file belongs");
        } else {
            drop(fs::File::create(&path).expect("a file where the folder belongs"));
        }
        let mut shell = smoke_ready();
        let outcome = run(&mut shell, Path::new("everything.exe"), workspace.path(), &|step| step);
        let error = outcome.expect_err(blocker);
        assert!(error.starts_with("could not prepare the smoke fixture"), "{blocker}: {error}");
    }
}
