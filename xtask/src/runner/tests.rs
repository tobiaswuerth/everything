use core::time::Duration;
use std::fs;
use std::io;

use super::{Shell as _, Step, SystemShell, has_warnings, verdict};

const WAIT: Duration = Duration::from_secs(20);

fn shell() -> (SystemShell, tempfile::TempDir) {
    let root = tempfile::tempdir().expect("temporary folder");
    (SystemShell::new(root.path()), root)
}

fn cmd(name: &str, script: &str) -> Step {
    Step::new(name, "cmd", &["/C", script])
}

#[test]
fn captured_output_sees_added_and_removed_variables() {
    let (mut shell, _root) = shell();
    let set = cmd("echo", "echo %EVERYTHING_TEST%").with_env("EVERYTHING_TEST", "bar");
    assert_eq!(shell.capture(&set).map(|text| text.trim().to_owned()), Ok("bar".to_owned()));
    let removed =
        cmd("probe", "if defined USERNAME (echo set) else (echo unset)").without_env("USERNAME");
    assert_eq!(shell.capture(&removed).map(|text| text.trim().to_owned()), Ok("unset".to_owned()));
}

#[test]
fn failing_and_missing_programs_are_errors() {
    let (mut shell, _root) = shell();
    let failed =
        shell.capture(&cmd("exit three", "echo out & echo err 1>&2 & exit 3")).expect_err("exit 3");
    assert!(failed.starts_with("exit three failed: out"), "{failed}");
    assert!(failed.contains("err"), "{failed}");
    let missing = Step::new("ghost", "definitely-not-installed-tool", &[]);
    let error = shell.capture(&missing).expect_err("not installed");
    assert!(error.contains("install it and retry"), "{error}");
    assert!(shell.run(&missing).is_err_and(|text| text.contains("install it and retry")));
    assert!(shell.launch(&missing).is_err_and(|text| text.contains("install it and retry")));
}

#[test]
fn runs_are_logged_and_judged_by_status_and_warnings() {
    let (mut shell, root) = shell();
    assert_eq!(shell.run(&cmd("ok step", "echo fine")), Ok(()));
    let log = root.path().join("target").join("gate").join("logs").join("ok-step.log");
    assert_eq!(fs::read_to_string(log).expect("log written").trim(), "fine");
    let failed = shell.run(&cmd("bad", "echo broken & exit 2")).expect_err("exit 2");
    assert!(failed.starts_with("bad failed:\nbroken") && failed.contains("bad.log"), "{failed}");
    let warned = shell.run(&cmd("warn", "echo warning: unused 1>&2")).expect_err("warning");
    assert!(warned.contains("printed warnings"), "{warned}");
}

#[test]
fn warnings_count_even_in_logs_that_are_not_utf8() {
    let (mut shell, root) = shell();
    let mut bytes = b"caf\xe9 in a legacy code page\r\n".to_vec();
    bytes.extend_from_slice(b"warning: unused variable\r\n");
    let mut file = fs::File::create(root.path().join("output.bin")).expect("create");
    io::Write::write_all(&mut file, &bytes).expect("write");
    drop(file);
    let warned = shell.run(&cmd("mixed", "type output.bin")).expect_err("warning");
    assert!(warned.contains("printed warnings") && warned.contains("unused variable"), "{warned}");
}

#[test]
fn a_log_folder_that_cannot_be_made_is_an_error() {
    let root = tempfile::tempdir().expect("temporary folder");
    drop(fs::File::create(root.path().join("target")).expect("block target"));
    let mut shell = SystemShell::new(root.path());
    assert!(shell.run(&cmd("any", "echo x")).is_err());
}

#[test]
fn launched_processes_report_their_exit_code() {
    let (mut shell, _root) = shell();
    let pid = shell.launch(&cmd("quick", "exit 4")).expect("starts");
    assert_eq!(shell.wait(pid, WAIT), Some(4_i32));
    assert_eq!(shell.wait(u32::MAX, Duration::ZERO), None);
}

#[test]
fn console_processes_refuse_a_polite_close_but_can_be_killed() {
    let (mut shell, _root) = shell();
    let pid =
        shell.launch(&Step::new("pinger", "ping", &["-n", "60", "127.0.0.1"])).expect("starts");
    assert!(!shell.close(pid));
    assert_eq!(shell.wait(pid, Duration::ZERO), None);
    assert!(shell.kill(pid));
    assert!(shell.wait(pid, WAIT).is_some());
    assert!(!shell.kill(pid));
}

#[test]
fn warnings_are_lines_starting_with_warning_in_any_case() {
    assert!(has_warnings("x\nwarning: unused import\n"));
    assert!(has_warnings("warning[license]: x"));
    assert!(has_warnings("Warning: Unknown configuration option `bogus`"));
    assert!(has_warnings("WARNING[x]: shouted"));
    assert!(!has_warnings("warnings: plural\nWarn: short"));
    assert!(!has_warnings("no warnings: here\n  warning: indented"));
}

#[test]
fn failures_show_only_the_end_of_the_log() {
    let step = Step::new("long", "x", &[]);
    let log = (0..100_u32).map(|line| format!("line {line}\n")).collect::<Vec<_>>().concat();
    let error = verdict(&step, false, &log).expect_err("failed");
    assert!(error.starts_with("long failed:\nline 60\n") && error.ends_with("line 99"), "{error}");
    assert_eq!(verdict(&step, true, "all good"), Ok(()));
}

#[test]
fn a_log_that_cannot_be_created_is_an_error() {
    let (mut shell, root) = shell();
    let logs = root.path().join("target").join("gate").join("logs");
    fs::create_dir_all(logs.join("blocked.log")).expect("a folder where the log belongs");
    assert!(shell.run(&cmd("blocked", "echo x > ran.txt")).is_err());
    assert!(!root.path().join("ran.txt").exists(), "the step does not start without its log");
}

#[test]
fn a_log_that_its_step_deleted_is_an_error() {
    let (mut shell, _root) = shell();
    let outcome = shell.run(&cmd("vanish", "del target\\gate\\logs\\vanish.log"));
    assert!(outcome.is_err_and(|error| !error.contains("failed")), "the log is gone, not judged");
}
