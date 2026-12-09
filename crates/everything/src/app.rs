pub(crate) mod cli;
pub(crate) mod controller;
mod format;
mod results;
mod ui;

use core::error::Error;
use core::fmt;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cli::Start;

use crate::system::data_dir;
use crate::system::store::SettingsStore;

#[cfg(test)]
mod tests;

const USAGE_ERROR: u8 = 2;

pub(crate) type Launch<'launch> =
    &'launch dyn Fn(SettingsStore, Start) -> Result<(), Box<dyn Error>>;

pub(crate) struct Outputs<'streams> {
    error: &'streams mut dyn Write,
    output: &'streams mut dyn Write,
}

impl fmt::Debug for Outputs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Outputs")
    }
}

impl<'streams> Outputs<'streams> {
    pub(crate) fn new(output: &'streams mut dyn Write, error: &'streams mut dyn Write) -> Self {
        Self { error, output }
    }
}

fn emit(stream: &mut dyn Write, text: &str, code: ExitCode) -> ExitCode {
    stream.write_all(text.as_bytes()).map_or(ExitCode::FAILURE, |()| code)
}

fn prepare(appdata: &Path) -> Result<PathBuf, String> {
    data_dir::resolve(appdata, &mut data_dir::random_suffix).map_err(|error| {
        format!("could not prepare the data folder in {}: {error}", appdata.display())
    })
}

pub(crate) fn launch_window(store: SettingsStore, start: Start) -> Result<(), Box<dyn Error>> {
    ui::launch(store, start).map_err(Into::into)
}

pub(crate) fn run<I>(
    arguments: I,
    appdata: Option<PathBuf>,
    launch: Launch<'_>,
    outputs: &mut Outputs<'_>,
) -> ExitCode
where
    I: IntoIterator<Item = OsString>,
{
    let failed = |message: String| format!("error: {message}\n");
    match cli::parse(arguments) {
        Ok(cli::Command::Gui(start)) => {
            let outcome = appdata
                .ok_or_else(|| "APPDATA is not set; everything keeps its settings there".to_owned())
                .and_then(|base| prepare(&base))
                .and_then(|dir| {
                    launch(SettingsStore::in_dir(&dir), start).map_err(|error| error.to_string())
                });
            outcome.map_or_else(
                |message| emit(outputs.error, &failed(message), ExitCode::FAILURE),
                |()| ExitCode::SUCCESS,
            )
        }
        Ok(cli::Command::Help) => emit(outputs.output, cli::USAGE, ExitCode::SUCCESS),
        Ok(cli::Command::Version) => {
            let version = format!("everything {}\n", env!("CARGO_PKG_VERSION"));
            emit(outputs.output, &version, ExitCode::SUCCESS)
        }
        Err(message) => {
            let text = failed(format!("{message}\n\n{}", cli::USAGE));
            emit(outputs.error, &text, ExitCode::from(USAGE_ERROR))
        }
    }
}
