use std::ffi::OsString;

use crate::ui::Start;

#[cfg(test)]
mod tests;

pub(crate) const USAGE: &str = "Usage: everything [--minimized | --hidden | --help | --version]\n\nOpens the file search window. --minimized starts it minimized; --hidden starts it off-screen\nwithout a taskbar button or tray icon, for automated checks; closing it quits.\n";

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
