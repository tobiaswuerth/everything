use core::error::Error;
use core::fmt;

use globset::{Glob, GlobBuilder, GlobSet};

#[cfg(test)]
mod tests;

// Far above real use, and low enough that compiling a list takes at most about 0.2 s: without the
// limit on all characters, 10'000 patterns of 1'000 characters took seconds.
const LONGEST_PATTERN: usize = 1000;
const MOST_CHARACTERS: usize = 200_000;
const MOST_PATTERNS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PatternKind {
    Name,
    Path,
}

impl PatternKind {
    const fn list(self) -> &'static str {
        match self {
            Self::Name => "names",
            Self::Path => "paths",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PatternError {
    Invalid { pattern: String, reason: String },
    TooMuch { list: &'static str, most: usize, size: usize, unit: &'static str },
}

impl fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { pattern, reason } => {
                write!(formatter, "invalid pattern \"{pattern}\": {reason}")
            }
            Self::TooMuch { list, most, size, unit } => write!(
                formatter,
                "the excluded {list} hold {size} {unit}; remove some, at most {most} fit"
            ),
        }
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
    let used: Vec<&str> = patterns
        .iter()
        .map(|pattern| pattern.trim())
        .filter(|pattern| !pattern.is_empty())
        .collect();
    checked_size(&used, kind)?;
    let globs = used
        .into_iter()
        .map(|pattern| glob(pattern, kind))
        .collect::<Result<Vec<Glob>, PatternError>>()?;
    GlobSet::new(globs).map_err(|failure| PatternError::Invalid {
        pattern: patterns.join(", "),
        reason: failure.kind().to_string(),
    })
}

fn checked_size(patterns: &[&str], kind: PatternKind) -> Result<(), PatternError> {
    let mut characters: usize = 0;
    for pattern in patterns {
        let length = pattern.chars().count();
        if length > LONGEST_PATTERN {
            let reason =
                format!("it has {length} characters; shorten it to at most {LONGEST_PATTERN}");
            return Err(PatternError::Invalid { pattern: (*pattern).to_owned(), reason });
        }
        characters = characters.saturating_add(length);
    }
    let sizes =
        [(patterns.len(), MOST_PATTERNS, "patterns"), (characters, MOST_CHARACTERS, "characters")];
    sizes.into_iter().find(|&(size, most, _)| size > most).map_or(Ok(()), |(size, most, unit)| {
        Err(PatternError::TooMuch { list: kind.list(), most, size, unit })
    })
}

fn glob(pattern: &str, kind: PatternKind) -> Result<Glob, PatternError> {
    let error = |reason: String| PatternError::Invalid { pattern: pattern.to_owned(), reason };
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
