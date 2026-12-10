use core::error::Error;
use core::fmt;

use std::collections::HashSet;

use globset::{Glob, GlobBuilder, GlobSet};

#[cfg(test)]
mod tests;

// Far above real use. The limit on all characters keeps compiling a list under about 0.1 s and
// within what one search can hold: lists of about 200'000 characters no longer compile.
const LIMITS: Limits = Limits { characters: 100_000, longest: 1000, patterns: 10_000 };

// Names such as [old] or {GUID} are common, and a rule also matches its exact text. Only [ and {
// give a text another meaning as a glob, and no Windows name holds * or ?.
const GLOB_OPENERS: [char; 2] = ['[', '{'];

#[derive(Clone, Copy, Debug)]
struct Limits {
    characters: usize,
    longest: usize,
    patterns: usize,
}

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
    TooComplex { list: &'static str, reason: String },
    TooMuch { list: &'static str, most: usize, size: usize, unit: &'static str },
}

impl fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { pattern, reason } => {
                write!(formatter, "invalid pattern \"{pattern}\": {reason}")
            }
            Self::TooComplex { list, reason } => write!(
                formatter,
                "the excluded {list} are too complex to search together ({reason}); remove or \
                 shorten some"
            ),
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
    exact_names: HashSet<String>,
    exact_paths: HashSet<String>,
    names: GlobSet,
    paths: GlobSet,
}

impl ExcludeRules {
    pub(crate) fn excludes_name(&self, name: &str) -> bool {
        self.names.is_match(name) || is_exact(&self.exact_names, name)
    }

    pub(crate) fn excludes_path(&self, path: &str) -> bool {
        let normalized = normalize(path);
        self.paths.is_match(&normalized) || is_exact(&self.exact_paths, &normalized)
    }

    pub(crate) fn has_path_rules(&self) -> bool {
        !self.paths.is_empty()
    }

    fn limited(names: &[String], paths: &[String], limits: Limits) -> Result<Self, PatternError> {
        Ok(Self {
            names: build(names, PatternKind::Name, limits)?,
            paths: build(paths, PatternKind::Path, limits)?,
            exact_names: exact_texts(names, PatternKind::Name),
            exact_paths: exact_texts(paths, PatternKind::Path),
        })
    }

    pub(crate) fn new(names: &[String], paths: &[String]) -> Result<Self, PatternError> {
        Self::limited(names, paths, LIMITS)
    }
}

fn build(patterns: &[String], kind: PatternKind, limits: Limits) -> Result<GlobSet, PatternError> {
    let used: Vec<&str> = patterns
        .iter()
        .map(|pattern| pattern.trim())
        .filter(|pattern| !pattern.is_empty())
        .collect();
    checked_size(&used, kind, limits)?;
    let globs = used
        .into_iter()
        .map(|pattern| glob(pattern, kind))
        .collect::<Result<Vec<Glob>, PatternError>>()?;
    GlobSet::new(globs).map_err(|failure| PatternError::TooComplex {
        list: kind.list(),
        reason: failure.kind().to_string(),
    })
}

fn checked_size(patterns: &[&str], kind: PatternKind, limits: Limits) -> Result<(), PatternError> {
    let mut characters: usize = 0;
    for pattern in patterns {
        let length = pattern.chars().count();
        if length > limits.longest {
            let most = limits.longest;
            let reason = format!("it has {length} characters; shorten it to at most {most}");
            return Err(PatternError::Invalid { pattern: (*pattern).to_owned(), reason });
        }
        characters = characters.saturating_add(length);
    }
    let sizes = [
        (patterns.len(), limits.patterns, "patterns"),
        (characters, limits.characters, "characters"),
    ];
    sizes.into_iter().find(|&(size, most, _)| size > most).map_or(Ok(()), |(size, most, unit)| {
        Err(PatternError::TooMuch { list: kind.list(), most, size, unit })
    })
}

// Text written the way the matching compares it: separators as /, no trailing one, lower case.
fn comparable(text: &str, kind: PatternKind) -> String {
    match kind {
        PatternKind::Name => text.to_lowercase(),
        PatternKind::Path => normalize(text).trim_end_matches('/').to_lowercase(),
    }
}

fn exact_texts(patterns: &[String], kind: PatternKind) -> HashSet<String> {
    let literal = patterns.iter().map(|pattern| pattern.trim());
    literal.filter(|text| text.contains(GLOB_OPENERS)).map(|text| comparable(text, kind)).collect()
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

fn is_exact(texts: &HashSet<String>, text: &str) -> bool {
    !texts.is_empty() && text.contains(GLOB_OPENERS) && texts.contains(&text.to_lowercase())
}

fn normalize(text: &str) -> String {
    text.replace('\\', "/")
}
