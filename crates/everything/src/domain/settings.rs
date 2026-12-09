use core::iter;

use serde::{Deserialize, Serialize};

use super::filter::{ExcludeRules, PatternError};

#[cfg(test)]
mod tests;

const DEFAULT_EXCLUDED_NAMES: [&str; 3] = [".venv", "__pycache__", "node_modules"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Theme {
    Dark,
    #[default]
    Light,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    exclude_names: Vec<String>,
    exclude_paths: Vec<String>,
    roots: Vec<String>,
    theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            exclude_names: DEFAULT_EXCLUDED_NAMES.map(str::to_owned).to_vec(),
            exclude_paths: Vec::new(),
            roots: Vec::new(),
            theme: Theme::default(),
        }
    }
}

impl Settings {
    pub(crate) fn roots(&self) -> &[String] {
        &self.roots
    }

    pub(crate) fn rules(&self) -> Result<ExcludeRules, PatternError> {
        ExcludeRules::new(&self.exclude_names, &self.exclude_paths)
    }

    pub(crate) fn scan_key(&self) -> String {
        [&self.roots, &self.exclude_names, &self.exclude_paths]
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

    pub(crate) const fn theme(&self) -> Theme {
        self.theme
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SettingsDraft {
    exclude_names: String,
    exclude_paths: String,
    roots: String,
    theme: Theme,
}

impl SettingsDraft {
    pub(crate) const fn exclude_names_mut(&mut self) -> &mut String {
        &mut self.exclude_names
    }

    pub(crate) const fn exclude_paths_mut(&mut self) -> &mut String {
        &mut self.exclude_paths
    }

    pub(crate) fn new(settings: &Settings) -> Self {
        Self {
            exclude_names: settings.exclude_names.join("\n"),
            exclude_paths: settings.exclude_paths.join("\n"),
            roots: settings.roots.join("\n"),
            theme: settings.theme,
        }
    }

    pub(crate) fn parse(&self) -> Result<Settings, PatternError> {
        let settings = Settings {
            exclude_names: lines(&self.exclude_names),
            exclude_paths: lines(&self.exclude_paths),
            roots: lines(&self.roots),
            theme: self.theme,
        };
        drop(settings.rules()?);
        Ok(settings)
    }

    pub(crate) const fn roots_mut(&mut self) -> &mut String {
        &mut self.roots
    }

    pub(crate) const fn theme_mut(&mut self) -> &mut Theme {
        &mut self.theme
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect()
}
