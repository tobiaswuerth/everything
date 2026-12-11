mod arch;
mod cycles;
mod dupes;
mod fence;
mod metrics;
mod modules;
mod tokens;

use core::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use proc_macro2::Span;

use crate::config::{SOURCE_FILES, SOURCE_ROOTS};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Finding {
    file: String,
    line: usize,
    message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

pub(crate) struct Source {
    path: String,
    syntax: syn::File,
    text: String,
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Source({})", self.path)
    }
}

impl Source {
    fn finding(&self, span: Span, message: String) -> Finding {
        Finding { file: self.path.clone(), line: span.start().line, message }
    }

    pub(crate) fn parse(path: &str, text: &str) -> Result<Self, String> {
        let syntax = syn::parse_file(text).map_err(|error| format!("{path}: {error}"))?;
        Ok(Self { path: path.to_owned(), syntax, text: text.to_owned() })
    }
}

pub(crate) fn check(root: &Path) -> Result<Vec<Finding>, String> {
    let mut sources = Vec::new();
    for source_root in SOURCE_ROOTS {
        collect(root, &root.join(source_root), &mut sources)?;
    }
    for file in SOURCE_FILES {
        sources.push(read(root, &root.join(file))?);
    }
    Ok(check_sources(&sources))
}

pub(crate) fn check_sources(sources: &[Source]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for source in sources {
        metrics::check(source, &mut findings);
        arch::check(source, &mut findings);
        fence::check(source, &mut findings);
        modules::check(source, &mut findings);
    }
    metrics::check_types(sources, &mut findings);
    cycles::check(sources, &mut findings);
    dupes::check(sources, &mut findings);
    findings.sort();
    findings.dedup();
    findings
}

fn failure(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

fn collect(root: &Path, dir: &Path, sources: &mut Vec<Source>) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .and_then(|entries| entries.map(|entry| entry.map(|found| found.path())).collect())
        .map_err(failure(dir))?;
    paths.sort();
    for folder in paths.iter().filter(|path| path.is_dir()) {
        collect(root, folder, sources)?;
    }
    for file in
        paths.iter().filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
    {
        sources.push(read(root, file)?);
    }
    Ok(())
}

fn read(root: &Path, file: &Path) -> Result<Source, String> {
    let text = fs::read_to_string(file).map_err(failure(file))?;
    let relative = file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/");
    Source::parse(&relative, &text)
}
