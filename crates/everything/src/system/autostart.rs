use core::fmt;
use std::path::{Path, PathBuf};
use std::{env, io};

use super::win32::{self, Key, Raw, Values};

#[cfg(test)]
mod tests;

// The argument of the start at sign-in.
pub(crate) const BACKGROUND: &str = "--background";
// The app's value in the current user's list of programs Windows starts at sign-in. Value names
// ignore case, and voidtools' Everything names its own value "Everything", so this one differs.
const NAME: &str = "everything-index";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
// Where Task Manager keeps, under the same name, whether its list of startup apps switched the
// value off. Undocumented: Task Manager writes a first byte of 3 once it switched the value off
// and 2 once it switched it on again; an odd first byte counts as off, the bit that tells them
// apart.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

// What Windows starts under the app's name when the user signs in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Registered {
    #[default]
    Nothing,
    // Another copy of the app, by the command Windows runs.
    Other(String),
    This,
}

pub(crate) trait Autostart: fmt::Debug {
    fn registered(&self) -> io::Result<Registered>;
    // Makes Windows start this copy at sign-in, or nothing; a change that fails changes nothing.
    fn set(&self, on: bool) -> io::Result<()>;
}

#[derive(Debug)]
pub(crate) struct RunKey {
    command: Result<String, String>,
    values: Box<dyn Values>,
}

impl RunKey {
    pub(crate) fn current_user() -> Self {
        Self::new(Box::new(Key::current_user()), env::current_exe())
    }

    fn mine(&self) -> io::Result<&str> {
        self.command.as_deref().map_err(|reason| {
            io::Error::other(format!("cannot tell where this copy of the app is: {reason}"))
        })
    }

    fn new(values: Box<dyn Values>, exe: io::Result<PathBuf>) -> Self {
        let command = exe.map_err(|error| error.to_string()).and_then(|path| command(&path));
        Self { command, values }
    }

    // Puts the entry back exactly as it was before a change whose second half failed.
    fn restore(&self, before: Option<&Raw>, error: io::Error) -> io::Error {
        let restored = before.map_or_else(
            || self.values.delete(RUN, NAME),
            |raw| self.values.set_raw(RUN, NAME, raw),
        );
        match restored {
            Ok(()) => error,
            Err(failed) => {
                io::Error::other(format!("{error}; putting the entry back failed too: {failed}"))
            }
        }
    }
}

impl Autostart for RunKey {
    fn registered(&self) -> io::Result<Registered> {
        let mine = self.mine()?;
        let run = self.values.string(RUN, NAME)?;
        let mark = self.values.binary(APPROVED, NAME)?;
        Ok(registered(run, mark.as_deref(), mine))
    }

    // The entry changes first, then Task Manager's mark goes, which would keep an entry switched
    // off; where the mark cannot go, the entry is put back.
    fn set(&self, on: bool) -> io::Result<()> {
        let mine = self.mine()?;
        let before = self.values.raw(RUN, NAME)?;
        if on {
            self.values.set_string(RUN, NAME, mine)?;
        } else {
            self.values.delete(RUN, NAME)?;
        }
        self.values.delete(APPROVED, NAME).map_err(|error| self.restore(before.as_ref(), error))
    }
}

// Windows runs the command as text, so a path that is not valid Unicode cannot be written as one.
fn command(exe: &Path) -> Result<String, String> {
    exe.to_str()
        .map(|path| format!("\"{path}\" {BACKGROUND}"))
        .ok_or_else(|| format!("its path is not valid Unicode: {}", exe.display()))
}

// An entry switched off in Task Manager, or one that names nothing, starts nothing. Windows
// compares paths as it compares names, ignoring case.
fn registered(run: Option<String>, mark: Option<&[u8]>, mine: &str) -> Registered {
    let switched_off = mark.and_then(<[u8]>::first).is_some_and(|first| !first.is_multiple_of(2));
    match run {
        Some(command) if !switched_off && !command.trim().is_empty() => {
            if win32::same_name(&command, mine) {
                Registered::This
            } else {
                Registered::Other(command)
            }
        }
        Some(_) | None => Registered::Nothing,
    }
}
