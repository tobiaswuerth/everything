use core::error::Error;
use core::fmt;

use globset::{Glob, GlobBuilder, GlobSet};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PatternKind {
    Name,
    Path,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatternError {
    pattern: String,
    reason: String,
}

impl fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid pattern \"{}\": {}", self.pattern, self.reason)
    }
}

impl Error for PatternError {}

#[derive(Clone, Debug, Default)]
pub(crate) struct ExcludeRules {
    names: GlobSet,
    paths: GlobSet,
}

impl ExcludeRules {
    pub(crate) fn excludes_name(&self, name: &str) -> bool {
        self.names.is_match(name)
    }

    pub(crate) fn excludes_path(&self, path: &str) -> bool {
        self.paths.is_match(normalize(path))
    }

    pub(crate) fn has_path_rules(&self) -> bool {
        !self.paths.is_empty()
    }

    pub(crate) fn new(names: &[String], paths: &[String]) -> Result<Self, PatternError> {
        Ok(Self {
            names: build(names, PatternKind::Name)?,
            paths: build(paths, PatternKind::Path)?,
        })
    }
}

fn build(patterns: &[String], kind: PatternKind) -> Result<GlobSet, PatternError> {
    let globs = patterns
        .iter()
        .map(|pattern| pattern.trim())
        .filter(|pattern| !pattern.is_empty())
        .map(|pattern| glob(pattern, kind))
        .collect::<Result<Vec<Glob>, PatternError>>()?;
    GlobSet::new(globs).map_err(|failure| PatternError {
        pattern: patterns.join(", "),
        reason: failure.kind().to_string(),
    })
}

fn glob(pattern: &str, kind: PatternKind) -> Result<Glob, PatternError> {
    let error = |reason: String| PatternError { pattern: pattern.to_owned(), reason };
    if kind == PatternKind::Name && pattern.contains(['\\', '/']) {
        return Err(error(
            "a name pattern cannot contain \\ or /; add it to the excluded paths instead"
                .to_owned(),
        ));
    }
    GlobBuilder::new(normalize(pattern).trim_end_matches('/'))
        .case_insensitive(true)
        .literal_separator(true)
        .backslash_escape(false)
        .build()
        .map_err(|failure| error(failure.kind().to_string()))
}

fn normalize(text: &str) -> String {
    text.replace('\\', "/")
}
