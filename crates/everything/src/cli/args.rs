use std::ffi::OsString;

use crate::ui::Start;

#[cfg(test)]
mod tests;

pub(crate) const USAGE: &str = "Usage: everything [--minimized | --hidden | --help | --version]\n\nOpens the file search window. --minimized starts it minimized; --hidden starts it off-screen\nwithout a taskbar button or tray icon, for automated checks; closing it quits.\n";

const OPTIONS: [(&str, Command); 6] = [
    ("--minimized", Command::Gui(Start::Minimized)),
    ("--hidden", Command::Gui(Start::Hidden)),
    ("--help", Command::Help),
    ("-h", Command::Help),
    ("--version", Command::Version),
    ("-V", Command::Version),
];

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
    let Some(argument) = rest.next() else { return Ok(Command::Gui(Start::Normal)) };
    let named = OPTIONS.iter().find(|&&(name, _)| argument == name);
    let command = named
        .map(|&(_, command)| command)
        .ok_or_else(|| format!("unknown argument: {}", argument.to_string_lossy()))?;
    rest.next().map_or(Ok(command), |extra| {
        Err(format!("unexpected argument: {}", extra.to_string_lossy()))
    })
}
