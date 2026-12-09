use std::ffi::OsString;

pub(crate) const USAGE: &str = "Usage: everything [--minimized | --hidden | --help | --version]\n\nOpens the file search window. --minimized starts it minimized; --hidden starts it off-screen\nwithout a taskbar button, for automated checks.\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Hidden,
    Minimized,
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Gui(Start),
    Help,
    Version,
}

pub(crate) fn parse<I>(arguments: I) -> Result<Command, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut rest = arguments.into_iter().skip(1);
    let command = match rest.next() {
        None => return Ok(Command::Gui(Start::Normal)),
        Some(argument) if argument == "--minimized" => Command::Gui(Start::Minimized),
        Some(argument) if argument == "--hidden" => Command::Gui(Start::Hidden),
        Some(argument) if argument == "--help" || argument == "-h" => Command::Help,
        Some(argument) if argument == "--version" || argument == "-V" => Command::Version,
        Some(argument) => {
            return Err(format!("unknown argument: {}", argument.to_string_lossy()));
        }
    };
    rest.next().map_or(Ok(command), |extra| {
        Err(format!("unexpected argument: {}", extra.to_string_lossy()))
    })
}

#[cfg(test)]
mod tests {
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
        assert_eq!(
            parse(arguments(&["--help", "more"])),
            Err("unexpected argument: more".to_owned())
        );
    }
}
