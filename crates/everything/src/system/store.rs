use core::error::Error;
use core::fmt;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process;

use crate::domain::settings::Settings;

#[cfg(test)]
mod tests;

const FILE_NAME: &str = "settings.toml";

#[derive(Debug)]
pub(crate) enum StoreError {
    Changed { current: Settings, path: PathBuf },
    Io { path: PathBuf, source: io::Error },
    Parse { path: PathBuf, message: String },
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Changed { current: _, path } => write!(
                formatter,
                "{} was changed by another program; open Settings again to edit its current contents",
                path.display()
            ),
            Self::Io { path, source } => {
                write!(formatter, "could not access {}: {source}", path.display())
            }
            Self::Parse { path, message } => write!(
                formatter,
                "{} is not valid; fix or delete it ({})",
                path.display(),
                message.trim()
            ),
        }
    }
}

impl Error for StoreError {}

#[derive(Clone, Debug)]
pub(crate) struct SettingsStore {
    dir: PathBuf,
    path: PathBuf,
}

impl SettingsStore {
    pub(crate) fn in_dir(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf(), path: dir.join(FILE_NAME) }
    }

    fn io_error(&self, source: io::Error) -> StoreError {
        StoreError::Io { path: self.path.clone(), source }
    }

    pub(crate) fn load(&self) -> Result<Settings, StoreError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
            Err(source) => return Err(self.io_error(source)),
        };
        toml::from_str(&text).map_err(|error| StoreError::Parse {
            path: self.path.clone(),
            message: error.to_string(),
        })
    }

    pub(crate) fn save(&self, expected: &Settings, settings: &Settings) -> Result<(), StoreError> {
        let current = self.load()?;
        if current != *expected {
            return Err(StoreError::Changed { current, path: self.path.clone() });
        }
        self.write(settings).map_err(|source| self.io_error(source))
    }

    fn write(&self, settings: &Settings) -> io::Result<()> {
        let text = toml::to_string(settings).map_err(io::Error::other)?;
        fs::create_dir_all(&self.dir)?;
        let temporary = self.path.with_extension(format!("toml.{}.tmp", process::id()));
        write_synced(&temporary, text.as_bytes())
            .and_then(|()| fs::rename(&temporary, &self.path))
            .inspect_err(|_| drop(fs::remove_file(&temporary)))
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
