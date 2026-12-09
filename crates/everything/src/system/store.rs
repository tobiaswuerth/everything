use core::error::Error;
use core::fmt;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::domain::layout::Layout;
use crate::domain::settings::Settings;

#[cfg(test)]
mod tests;

const LAYOUT_FILE: &str = "layout.toml";
const SETTINGS_FILE: &str = "settings.toml";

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
                "{} was changed by another program, so nothing was saved",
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
struct TomlFile {
    dir: PathBuf,
    path: PathBuf,
}

impl TomlFile {
    fn in_dir(dir: &Path, name: &str) -> Self {
        Self { dir: dir.to_path_buf(), path: dir.join(name) }
    }

    fn io_error(&self, source: io::Error) -> StoreError {
        StoreError::Io { path: self.path.clone(), source }
    }

    fn load<T>(&self) -> Result<T, StoreError>
    where
        T: DeserializeOwned + Default,
    {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
            Err(source) => return Err(self.io_error(source)),
        };
        toml::from_str(&text).map_err(|error| StoreError::Parse {
            path: self.path.clone(),
            message: error.to_string(),
        })
    }

    fn write<T>(&self, value: &T) -> Result<(), StoreError>
    where
        T: Serialize,
    {
        self.write_text(value).map_err(|source| self.io_error(source))
    }

    fn write_text<T>(&self, value: &T) -> io::Result<()>
    where
        T: Serialize,
    {
        let text = toml::to_string(value).map_err(io::Error::other)?;
        fs::create_dir_all(&self.dir)?;
        let temporary = self.path.with_extension(format!("toml.{}.tmp", process::id()));
        write_synced(&temporary, text.as_bytes())
            .and_then(|()| fs::rename(&temporary, &self.path))
            .inspect_err(|_| drop(fs::remove_file(&temporary)))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SettingsStore {
    file: TomlFile,
}

impl SettingsStore {
    pub(crate) fn in_dir(dir: &Path) -> Self {
        Self { file: TomlFile::in_dir(dir, SETTINGS_FILE) }
    }

    pub(crate) fn load(&self) -> Result<Settings, StoreError> {
        self.file.load()
    }

    pub(crate) fn save(&self, expected: &Settings, settings: &Settings) -> Result<(), StoreError> {
        let current: Settings = self.file.load()?;
        if current != *expected {
            return Err(StoreError::Changed { current, path: self.file.path.clone() });
        }
        self.file.write(settings)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LayoutStore {
    file: TomlFile,
}

impl LayoutStore {
    pub(crate) fn in_dir(dir: &Path) -> Self {
        Self { file: TomlFile::in_dir(dir, LAYOUT_FILE) }
    }

    pub(crate) fn load(&self) -> Result<Layout, StoreError> {
        self.file.load::<Layout>().map(Layout::normalized)
    }

    pub(crate) fn save(&self, layout: &Layout) -> Result<(), StoreError> {
        self.file.write(layout)
    }
}
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
