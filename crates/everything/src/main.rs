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
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use cli::Outputs;

fn main() -> ExitCode {
    let (mut output, mut error) = (io::stdout(), io::stderr());
    let mut outputs = Outputs::new(&mut output, &mut error);
    let appdata = env::var_os("APPDATA").map(PathBuf::from);
    cli::run(env::args_os(), appdata, &cli::launch_window, &mut outputs)
}
