use core::fmt;
use std::ffi::OsString;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, io};

use super::windir;

#[cfg(test)]
mod tests;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EXPLORER: &str = "explorer.exe";

pub(crate) trait Desktop: fmt::Debug {
    fn open(&self, path: &Path) -> io::Result<()>;
    fn reveal(&self, path: &Path) -> io::Result<()>;
}

#[derive(Debug)]
pub(crate) struct Explorer {
    program: Result<PathBuf, String>,
}

impl Explorer {
    fn in_windows(windir: Option<OsString>) -> Self {
        Self { program: windir::folder(windir).map(|windows| windows.join(EXPLORER)) }
    }

    pub(crate) fn new() -> Self {
        Self::in_windows(env::var_os("WINDIR"))
    }

    fn program(&self) -> io::Result<&Path> {
        self.program
            .as_deref()
            .map_err(|reason| io::Error::new(io::ErrorKind::NotFound, reason.as_str()))
    }

    fn spawn(&self, argument: &str) -> io::Result<()> {
        Command::new(self.program()?)
            .raw_arg(argument)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(drop)
    }
}

impl Desktop for Explorer {
    fn open(&self, path: &Path) -> io::Result<()> {
        self.spawn(&open_argument(path))
    }

    fn reveal(&self, path: &Path) -> io::Result<()> {
        self.spawn(&reveal_argument(path))
    }
}

fn open_argument(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn reveal_argument(path: &Path) -> String {
    format!("/select,{}", open_argument(path))
}
