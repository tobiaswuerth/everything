use std::fs;
use std::io::{self, Write};
use std::os::windows::fs::OpenOptionsExt as _;

use super::{BrokenWriter, names, release_build, workspace};
use crate::gate::{Task, execute};
use crate::test_support::{FakeShell, smoke_ready, write_file};

// Fails once, at the first write after the given number of complete lines, then works again.
struct FailingWriter {
    failed: bool,
    lines_left: usize,
}

impl Write for FailingWriter {
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.lines_left == 0 && !self.failed {
            self.failed = true;
            return Err(io::Error::other("closed"));
        }
        let lines = buf.split(|&byte| byte == b'\n').count().saturating_sub(1);
        self.lines_left = self.lines_left.saturating_sub(lines);
        Ok(buf.len())
    }
}

fn gate_shell() -> FakeShell {
    smoke_ready()
        .output("coverage environment", "RUSTC_WRAPPER=llvm\n")
        .output("tracked files", "crates/everything/src/main.rs\0")
}

#[test]
fn a_closed_output_stops_every_stage_of_the_gate() {
    let root = workspace();
    release_build(root.path());
    let mut lines_that_stop = 0_u32;
    for lines_left in 0..100 {
        let outcome = execute(
            Task::Gate,
            &mut gate_shell(),
            root.path(),
            &mut FailingWriter { failed: false, lines_left },
        );
        if outcome.is_ok() {
            break;
        }
        assert_eq!(outcome, Err("closed".to_owned()), "{lines_left} lines were written");
        lines_that_stop = lines_that_stop.saturating_add(1);
    }
    assert!(lines_that_stop >= 20_u32, "{lines_that_stop} announcements");
    let properties =
        execute(Task::Properties, &mut FakeShell::default(), root.path(), &mut BrokenWriter);
    assert_eq!(properties, Err("closed".to_owned()));
}

#[test]
fn every_failing_step_stops_the_gate_with_its_own_message() {
    let root = workspace();
    release_build(root.path());
    let mut healthy = gate_shell();
    assert_eq!(execute(Task::Gate, &mut healthy, root.path(), &mut Vec::new()), Ok(()));
    let steps: Vec<&str> = healthy
        .calls()
        .iter()
        .filter_map(|call| call.split_once(' ').map(|(_kind, name)| name))
        .filter(|name| !name.starts_with("smoke"))
        .collect();
    assert!(steps.len() > 15, "{steps:?}");
    for step in steps {
        let mut shell = gate_shell().failing(step);
        let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
        assert_eq!(outcome, Err(format!("{step} failed")));
    }
}

#[test]
fn a_workspace_without_sources_stops_the_source_checks() {
    let empty = tempfile::tempdir().expect("temporary folder");
    let outcome = execute(Task::Check, &mut FakeShell::default(), empty.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.contains("everything")), "names the folder");
}

#[test]
fn scratch_folders_that_cannot_be_reset_stop_the_stage_that_needs_them() {
    for (task, scratch) in
        [(Task::Coverage, "smoke"), (Task::Gate, "secrets"), (Task::Gate, "package")]
    {
        let root = workspace();
        release_build(root.path());
        let gate = root.path().join("target").join("gate");
        fs::create_dir_all(&gate).expect("folder");
        drop(fs::File::create(gate.join(scratch)).expect("block"));
        let outcome = execute(task, &mut gate_shell(), root.path(), &mut Vec::new());
        assert!(outcome.is_err_and(|error| error.contains(scratch)), "{scratch}");
    }
}

#[test]
fn a_tracked_file_that_cannot_be_copied_stops_the_secret_scan() {
    let root = workspace();
    let locked = root.path().join("notes.txt");
    write_file(&locked, b"text");
    let _held = fs::OpenOptions::new().read(true).share_mode(0).open(&locked).expect("lock");
    let mut shell = gate_shell().output("tracked files", "notes.txt\0");
    let outcome = execute(Task::Gate, &mut shell, root.path(), &mut Vec::new());
    assert!(outcome.is_err_and(|error| error.starts_with("could not stage notes.txt")));
    assert_eq!(names(&shell).last(), Some(&"capture tracked files"));
}

#[test]
fn a_failing_build_stops_the_smoke_before_it_starts_the_app() {
    let root = workspace();
    let mut shell = smoke_ready().failing("build");
    let outcome = execute(Task::Smoke, &mut shell, root.path(), &mut Vec::new());
    assert_eq!(outcome, Err("build failed".to_owned()));
    assert_eq!(shell.calls(), ["run build"]);
}
