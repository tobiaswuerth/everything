extern crate alloc;

mod code;
mod config;
mod gate;
mod lcov;
mod pe;
mod runner;
mod secrets;
mod smoke;
#[cfg(test)]
mod test_support;

use std::env;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use runner::SystemShell;

fn main() -> ExitCode {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().unwrap_or(manifest).to_path_buf();
    gate::main(env::args().skip(1), &mut SystemShell::new(&root), &root, &mut io::stdout())
}
