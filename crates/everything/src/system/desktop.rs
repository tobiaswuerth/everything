use core::fmt;
use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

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
    program: PathBuf,
}

impl Explorer {
    pub(crate) fn new() -> Self {
        Self { program: PathBuf::from(EXPLORER) }
    }

    fn spawn(&self, argument: &str) -> io::Result<()> {
        let mut child = Command::new(&self.program)
            .raw_arg(argument)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        thread::Builder::new()
            .name("explorer".to_owned())
            .spawn(move || child.wait().map(drop))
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
