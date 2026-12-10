use core::error::Error;
use core::{fmt, str};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{atomic, data_dir};
use crate::domain::layout::Layout;
use crate::domain::settings::Settings;

#[cfg(test)]
mod tests;

const DELETE: u32 = 0x0001_0000;
const DELETE_ON_CLOSE: u32 = 0x0400_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const LAYOUT_FILE: &str = "layout.toml";
const LOCK_FILE: &str = "settings.lock";
const SETTINGS_FILE: &str = "settings.toml";
const SHARING_VIOLATION: i32 = 32;

#[derive(Debug)]
pub(crate) enum StoreError {
    Busy { path: PathBuf },
    Changed { current: Settings, path: PathBuf },
    Io { path: PathBuf, source: io::Error },
    Parse { path: PathBuf, message: String },
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy { path } => {
                write!(
                    formatter,
                    "{} is being saved by another instance; try again",
                    path.display()
                )
            }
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
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
            Err(source) => return Err(self.io_error(source)),
        };
        let text = str::from_utf8(&bytes)
            .map_err(|_not_text| self.parse_error("it is not UTF-8 text; save it as UTF-8"))?;
        toml::from_str(text).map_err(|error| self.parse_error(&error.to_string()))
    }

    fn parse_error(&self, message: &str) -> StoreError {
        StoreError::Parse { path: self.path.clone(), message: message.to_owned() }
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
        data_dir::ensure(&self.dir)?;
        atomic::replace(&self.path, |writer| writer.write_all(text.as_bytes()))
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

    // Held from the comparison to the write, so that of two instances saving at once one is told
    // the file changed instead of both writing. The file goes when the save ends, even when the
    // process is killed.
    fn locked(&self) -> Result<File, StoreError> {
        let lock = self.file.dir.join(LOCK_FILE);
        let opened = data_dir::ensure(&self.file.dir).and_then(|()| {
            OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .access_mode(GENERIC_WRITE | DELETE)
                .share_mode(0)
                .custom_flags(DELETE_ON_CLOSE)
                .open(&lock)
        });
        opened.map_err(|source| {
            if source.raw_os_error() == Some(SHARING_VIOLATION) {
                StoreError::Busy { path: self.file.path.clone() }
            } else {
                StoreError::Io { path: lock, source }
            }
        })
    }

    pub(crate) fn save(&self, expected: &Settings, settings: &Settings) -> Result<(), StoreError> {
        let _held = self.locked()?;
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
