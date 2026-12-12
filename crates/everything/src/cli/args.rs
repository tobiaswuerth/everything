use std::ffi::OsString;

use crate::system::autostart::BACKGROUND;
use crate::ui::Start;

#[cfg(test)]
mod tests;

pub(crate) const USAGE: &str = "Usage: everything [--background | --minimized | --hidden | --help | --version]\n\nOpens the file search window. --background starts it in the tray, or minimized where it does not\nkeep running there, as Windows starts it at sign-in; --minimized starts it minimized; --hidden\nstarts it off-screen without a taskbar button or tray icon, for automated checks; closing it quits.\n";

const OPTIONS: [(&str, Command); 7] = [
    (BACKGROUND, Command::Gui(Start::Background)),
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
