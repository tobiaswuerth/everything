#![windows_subsystem = "windows"]

extern crate alloc;

mod app;
mod cli;
mod domain;
mod system;
#[cfg(test)]
mod test_support;
mod ui;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use cli::Outputs;
use system::win32::{Console, Stream};

fn main() -> ExitCode {
    let (mut output, mut error) = (Console::new(Stream::Output), Console::new(Stream::Error));
    let mut outputs = Outputs::new(&mut output, &mut error);
    let appdata = env::var_os("APPDATA").map(PathBuf::from);
    cli::run(env::args_os(), appdata, &cli::launch_window, &mut outputs)
}
