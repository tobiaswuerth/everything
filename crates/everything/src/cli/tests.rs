use core::cell::RefCell;
use core::error::Error;
use core::iter;
use core::time::Duration;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::{Outputs, run, settled, summons};
use crate::system::instance::{self, Ask, Instance, Next};
use crate::test_support::write_file;
use crate::ui::Start;

const SOON: Duration = Duration::from_millis(100);

#[derive(Debug)]
struct No;

impl Ask for No {
    fn ask(&self, _question: &str) -> io::Result<bool> {
        Ok(false)
    }
}

struct Closed;

impl Write for Closed {
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("closed"))
    }

    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("closed"))
    }
}

struct Run {
    code: ExitCode,
    error: String,
    launched: Vec<String>,
    output: String,
}

fn start(arguments: &[&str], dir: Option<&str>, result: &Result<(), &str>) -> Run {
    let launched = RefCell::new(Vec::new());
    let launch = |data: &Path, start: Start| {
        launched.borrow_mut().push(format!("{} {start:?}", data.display()));
        result.map_err(Box::<dyn Error>::from)
    };
    let (mut output, mut error) = (Vec::new(), Vec::new());
    let all = iter::once("everything").chain(arguments.iter().copied()).map(OsString::from);
    let code =
        run(all, dir.map(PathBuf::from), &launch, &mut Outputs::new(&mut output, &mut error));
    Run {
        code,
        error: String::from_utf8_lossy(&error).into_owned(),
        launched: launched.into_inner(),
        output: String::from_utf8_lossy(&output).into_owned(),
    }
}

fn same(left: ExitCode, right: ExitCode) -> bool {
    format!("{left:?}") == format!("{right:?}")
}

#[test]
fn without_arguments_the_window_opens_with_the_data_folder() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let started = start(&[], appdata.path().to_str(), &Ok(()));
    assert!(same(started.code, ExitCode::SUCCESS));
    assert_eq!(started.launched.len(), 1);
    assert!(started.launched[0].contains("everything-index"), "{:?}", started.launched);
    assert!(started.launched[0].ends_with(" Normal"), "{:?}", started.launched);
    let minimized = start(&["--minimized"], appdata.path().to_str(), &Ok(()));
    assert!(minimized.launched[0].ends_with(" Minimized"), "{:?}", minimized.launched);
    assert!(appdata.path().join("everything-index").join(".everything-index").is_file());
    assert_eq!(started.output, "");
}

#[test]
fn a_data_folder_that_cannot_be_prepared_is_an_error() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let file = appdata.path().join("file");
    write_file(&file, b"");
    let started = start(&[], file.to_str(), &Ok(()));
    assert!(same(started.code, ExitCode::FAILURE));
    assert!(
        started.error.starts_with("error: could not prepare the data folder in "),
        "{}",
        started.error
    );
    assert_eq!(started.launched.len(), 0);
}

#[test]
fn a_window_that_cannot_open_or_a_missing_appdata_is_an_error() {
    let appdata = tempfile::tempdir().expect("temporary folder");
    let failed = start(&[], appdata.path().to_str(), &Err("no adapter"));
    assert!(same(failed.code, ExitCode::FAILURE));
    assert_eq!(failed.error, "error: no adapter\n");
    let missing = start(&[], None, &Ok(()));
    assert!(same(missing.code, ExitCode::FAILURE));
    assert_eq!(missing.error, "error: APPDATA is not set; everything keeps its settings there\n");
    assert_eq!(missing.launched.len(), 0);
}

#[test]
fn help_version_and_bad_arguments_print_and_exit_accordingly() {
    let help = start(&["--help"], None, &Ok(()));
    assert!(same(help.code, ExitCode::SUCCESS) && help.output.starts_with("Usage: everything"));
    let version = start(&["--version"], None, &Ok(()));
    assert_eq!(version.output, format!("everything {}\n", env!("CARGO_PKG_VERSION")));
    let bad = start(&["--bogus"], None, &Ok(()));
    assert!(same(bad.code, ExitCode::from(2)));
    assert!(
        bad.error.starts_with("error: unknown argument: --bogus\n\nUsage: everything"),
        "{}",
        bad.error
    );
}

#[test]
fn closed_output_streams_turn_into_failure() {
    let launch = |_dir: &Path, _start: Start| Ok(());
    let (mut closed_out, mut closed_err) = (Closed, Closed);
    let mut outputs = Outputs::new(&mut closed_out, &mut closed_err);
    let help =
        run([OsString::from("everything"), OsString::from("-h")], None, &launch, &mut outputs);
    assert!(same(help, ExitCode::FAILURE));
    let bad =
        run([OsString::from("everything"), OsString::from("-x")], None, &launch, &mut outputs);
    assert!(same(bad, ExitCode::FAILURE));
    drop(Closed.flush().expect_err("closed"));
    assert_eq!(format!("{outputs:?}"), "Outputs");
}

#[test]
fn only_a_normal_second_start_asks_the_running_app_for_its_window() {
    assert!(summons(Start::Normal));
    assert!(!summons(Start::Minimized));
    assert!(!summons(Start::Hidden));
    assert!(!summons(Start::Background), "a start at sign-in leaves a running app alone");
}

#[test]
fn a_start_opens_the_window_with_the_claim_of_its_data_folder_and_a_quiet_one_leaves() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let opened = RefCell::new(Vec::new());
    let open = |held: Option<Instance>| {
        opened.borrow_mut().push(held.is_some());
        Ok(())
    };
    settled(dir.path(), Start::Normal, &No, SOON, &open).expect("opens");
    assert_eq!(*opened.borrow(), [true]);
    let name = instance::name_for(dir.path()).expect("named");
    let Next::Run(held) = instance::settle(&name, false, &No, SOON).expect("claimed") else {
        panic!("the folder is free");
    };
    assert!(held.is_some());
    settled(dir.path(), Start::Minimized, &No, SOON, &open).expect("leaves quietly");
    assert_eq!(opened.borrow().len(), 1, "a second start opens nothing");
}

#[test]
fn a_start_for_a_folder_that_cannot_be_checked_or_whose_app_is_silent_is_an_error() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let open = |_held: Option<Instance>| Ok(());
    let missing = dir.path().join("missing");
    let unchecked = settled(&missing, Start::Normal, &No, SOON, &open).expect_err("no such folder");
    assert!(unchecked.to_string().starts_with("could not check for a running everything"));
    let name = instance::name_for(dir.path()).expect("named");
    let _running = instance::settle(&name, false, &No, SOON).expect("claimed");
    let silent = settled(dir.path(), Start::Normal, &No, SOON, &open).expect_err("no answer");
    assert!(silent.to_string().contains("does not answer"), "{silent}");
}
