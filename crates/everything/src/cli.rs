mod args;

use core::error::Error;
use core::fmt;
use core::time::Duration;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::system::instance::{Ask, Dialog, Instance, Next};
use crate::system::{data_dir, instance};
use crate::ui::{self, Start};

#[cfg(test)]
mod tests;

const USAGE_ERROR: u8 = 2;

pub(crate) type Launch<'launch> = &'launch dyn Fn(&Path, Start) -> Result<(), Box<dyn Error>>;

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

// One app runs for a data folder: a second start asks the user before it starts another.
pub(crate) fn launch_window(dir: &Path, start: Start) -> Result<(), Box<dyn Error>> {
    let open = |held: Option<Instance>| ui::launch(dir, start, held).map_err(Into::into);
    settled(dir, start, &Dialog, instance::PATIENCE, &open)
}

fn settled(
    dir: &Path,
    start: Start,
    ask: &dyn Ask,
    patience: Duration,
    open: &dyn Fn(Option<Instance>) -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let name = instance::name_for(dir)?;
    match instance::settle(&name, summons(start), ask, patience)? {
        Next::Run(held) => open(held),
        Next::Leave => Ok(()),
    }
}

// A start in the background, as at sign-in, minimized or hidden leaves a running app as it is.
const fn summons(start: Start) -> bool {
    matches!(start, Start::Normal)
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
    match args::parse(arguments) {
        Ok(args::Command::Gui(start)) => {
            let outcome = appdata
                .ok_or_else(|| "APPDATA is not set; everything keeps its settings there".to_owned())
                .and_then(|base| prepare(&base))
                .and_then(|dir| launch(&dir, start).map_err(|error| error.to_string()));
            outcome.map_or_else(
                |message| emit(outputs.error, &failed(message), ExitCode::FAILURE),
                |()| ExitCode::SUCCESS,
            )
        }
        Ok(args::Command::Help) => emit(outputs.output, args::USAGE, ExitCode::SUCCESS),
        Ok(args::Command::Version) => {
            let version = format!("everything {}\n", env!("CARGO_PKG_VERSION"));
            emit(outputs.output, &version, ExitCode::SUCCESS)
        }
        Err(message) => {
            let text = failed(format!("{message}\n\n{}", args::USAGE));
            emit(outputs.error, &text, ExitCode::from(USAGE_ERROR))
        }
    }
}
