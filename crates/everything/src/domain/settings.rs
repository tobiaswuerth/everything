use core::error::Error;
use core::ops::RangeInclusive;
use core::time::Duration;
use core::{fmt, iter};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::filter::{ExcludeRules, PatternError};

#[cfg(test)]
mod tests;

const DEFAULT_EXCLUDED_NAMES: [&str; 3] = [".venv", "__pycache__", "node_modules"];
const DEFAULT_RESCAN_MINUTES: u32 = 10;
pub(crate) const RESCAN_MINUTES: RangeInclusive<u32> = 1..=1440;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Theme {
    Dark,
    #[default]
    Light,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DraftError {
    Minutes(MinutesError),
    Pattern(PatternError),
    Root(RootError),
}

impl fmt::Display for DraftError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Minutes(error) => error.fmt(formatter),
            Self::Pattern(error) => error.fmt(formatter),
            Self::Root(error) => error.fmt(formatter),
        }
    }
}

impl Error for DraftError {}

impl From<MinutesError> for DraftError {
    fn from(error: MinutesError) -> Self {
        Self::Minutes(error)
    }
}

impl From<PatternError> for DraftError {
    fn from(error: PatternError) -> Self {
        Self::Pattern(error)
    }
}

impl From<RootError> for DraftError {
    fn from(error: RootError) -> Self {
        Self::Root(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MinutesError(u32);

impl fmt::Display for MinutesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (least, most) = (RESCAN_MINUTES.start(), RESCAN_MINUTES.end());
        write!(formatter, "the rescan interval must be {least} to {most} minutes, not {}", self.0)
    }
}

impl Error for MinutesError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32")]
struct Minutes(u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RootError(String);

impl fmt::Display for RootError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let root = self.0.escape_debug();
        write!(formatter, "the folder to index \"{root}\" must be a full path such as D:\\Data")
    }
}

impl Error for RootError {}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>")]
struct Roots(Vec<String>);

impl TryFrom<Vec<String>> for Roots {
    type Error = RootError;

    fn try_from(roots: Vec<String>) -> Result<Self, RootError> {
        let full = |root: &String| Path::new(root).is_absolute() && !root.contains('\0');
        let wrong = roots.iter().find(|root| !full(root)).cloned();
        wrong.map_or(Ok(Self(roots)), |root| Err(RootError(root)))
    }
}

impl TryFrom<u32> for Minutes {
    type Error = MinutesError;

    fn try_from(value: u32) -> Result<Self, MinutesError> {
        if RESCAN_MINUTES.contains(&value) { Ok(Self(value)) } else { Err(MinutesError(value)) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    close_to_tray: bool,
    exclude_names: Vec<String>,
    exclude_paths: Vec<String>,
    rescan: bool,
    rescan_minutes: Minutes,
    roots: Roots,
    // Whether the strip beside the list's scroll bar labels where the sorted column's values lie.
    scroll_map: bool,
    theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            exclude_names: DEFAULT_EXCLUDED_NAMES.map(str::to_owned).to_vec(),
            exclude_paths: Vec::new(),
            rescan: true,
            rescan_minutes: Minutes(DEFAULT_RESCAN_MINUTES),
            roots: Roots::default(),
            scroll_map: true,
            theme: Theme::default(),
        }
    }
}

impl Settings {
    pub(crate) const fn close_to_tray(&self) -> bool {
        self.close_to_tray
    }

    pub(crate) fn rescan_interval(&self) -> Option<Duration> {
        self.rescan.then_some(Duration::from_mins(u64::from(self.rescan_minutes.0)))
    }

    pub(crate) fn roots(&self) -> &[String] {
        &self.roots.0
    }

    pub(crate) fn rules(&self) -> Result<ExcludeRules, PatternError> {
        ExcludeRules::new(&self.exclude_names, &self.exclude_paths)
    }

    pub(crate) fn scan_key(&self) -> String {
        [&self.roots.0, &self.exclude_names, &self.exclude_paths]
            .into_iter()
            .flat_map(|list| {
                let items = list.iter().map(|item| format!("{}:{item}", item.len()));
                iter::once(list.len().to_string()).chain(items)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn scans_like(&self, other: &Self) -> bool {
        self.scan_key() == other.scan_key()
    }

    pub(crate) const fn scroll_map(&self) -> bool {
        self.scroll_map
    }

    pub(crate) const fn theme(&self) -> Theme {
        self.theme
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SettingsDraft {
    close_to_tray: bool,
    exclude_names: String,
    exclude_paths: String,
    rescan: bool,
    rescan_minutes: u32,
    roots: String,
    scroll_map: bool,
    theme: Theme,
}

impl SettingsDraft {
    pub(crate) const fn close_to_tray_mut(&mut self) -> &mut bool {
        &mut self.close_to_tray
    }

    pub(crate) const fn exclude_names_mut(&mut self) -> &mut String {
        &mut self.exclude_names
    }

    pub(crate) const fn exclude_paths_mut(&mut self) -> &mut String {
        &mut self.exclude_paths
    }

    pub(crate) fn new(settings: &Settings) -> Self {
        Self {
            close_to_tray: settings.close_to_tray,
            exclude_names: settings.exclude_names.join("\n"),
            exclude_paths: settings.exclude_paths.join("\n"),
            rescan: settings.rescan,
            rescan_minutes: settings.rescan_minutes.0,
            roots: settings.roots.0.join("\n"),
            scroll_map: settings.scroll_map,
            theme: settings.theme,
        }
    }

    pub(crate) fn parse(&self) -> Result<Settings, DraftError> {
        let settings = Settings {
            close_to_tray: self.close_to_tray,
            exclude_names: lines(&self.exclude_names),
            exclude_paths: lines(&self.exclude_paths),
            rescan: self.rescan,
            rescan_minutes: Minutes::try_from(self.rescan_minutes)?,
            roots: Roots::try_from(lines(&self.roots))?,
            scroll_map: self.scroll_map,
            theme: self.theme,
        };
        drop(settings.rules()?);
        Ok(settings)
    }

    pub(crate) const fn rescan_minutes_mut(&mut self) -> &mut u32 {
        &mut self.rescan_minutes
    }

    pub(crate) const fn rescan_mut(&mut self) -> &mut bool {
        &mut self.rescan
    }

    pub(crate) const fn roots_mut(&mut self) -> &mut String {
        &mut self.roots
    }

    pub(crate) const fn scroll_map_mut(&mut self) -> &mut bool {
        &mut self.scroll_map
    }

    pub(crate) const fn theme_mut(&mut self) -> &mut Theme {
        &mut self.theme
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect()
}
