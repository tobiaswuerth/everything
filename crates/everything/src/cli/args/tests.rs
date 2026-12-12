use core::iter;
use std::ffi::OsString;

use super::{Command, Start, parse};

fn arguments(values: &[&str]) -> Vec<OsString> {
    iter::once("everything").chain(values.iter().copied()).map(OsString::from).collect()
}

#[test]
fn no_arguments_start_the_window() {
    assert_eq!(parse(arguments(&[])), Ok(Command::Gui(Start::Normal)));
    assert_eq!(parse(Vec::<OsString>::new()), Ok(Command::Gui(Start::Normal)));
    assert_eq!(parse(arguments(&["--minimized"])), Ok(Command::Gui(Start::Minimized)));
    assert_eq!(parse(arguments(&["--hidden"])), Ok(Command::Gui(Start::Hidden)));
    assert_eq!(parse(arguments(&["--background"])), Ok(Command::Gui(Start::Background)));
}

#[test]
fn help_and_version_have_long_and_short_forms() {
    assert_eq!(parse(arguments(&["--help"])), Ok(Command::Help));
    assert_eq!(parse(arguments(&["-h"])), Ok(Command::Help));
    assert_eq!(parse(arguments(&["--version"])), Ok(Command::Version));
    assert_eq!(parse(arguments(&["-V"])), Ok(Command::Version));
}

#[test]
fn unknown_and_extra_arguments_are_rejected_by_name() {
    assert_eq!(parse(arguments(&["--bogus"])), Err("unknown argument: --bogus".to_owned()));
    assert_eq!(parse(arguments(&["--help", "more"])), Err("unexpected argument: more".to_owned()));
}
