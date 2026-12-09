#![windows_subsystem = "windows"]

extern crate alloc;

mod app;
mod domain;
mod system;
#[cfg(test)]
mod test_support;

use std::env;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use app::Outputs;

fn main() -> ExitCode {
    let (mut output, mut error) = (io::stdout(), io::stderr());
    let mut outputs = Outputs::new(&mut output, &mut error);
    let appdata = env::var_os("APPDATA").map(PathBuf::from);
    app::run(env::args_os(), appdata, &app::launch_window, &mut outputs)
}
