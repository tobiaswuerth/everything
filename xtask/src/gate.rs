use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::code;
use crate::runner::{Shell, Step};
use crate::smoke;

#[cfg(test)]
mod tests;

const CACHE_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# Build output of the gate's coverage run; cargo clean may delete it.\n";
const COVERAGE_TARGET: &str = "target/coverage";
const PROPTEST_SEED: &str = "20261209";
const REPORT_ARGS: [&str; 7] = [
    "llvm-cov",
    "report",
    "--fail-under-lines",
    "100",
    "--fail-under-functions",
    "100",
    "--show-missing-lines",
];
const USAGE: &str = "Usage: cargo xtask <task>\n\n  gate      run every check; exits non-zero if any fails\n  check     run format, source and lint checks only\n  coverage  run the tests and the smoke under coverage\n  smoke     build and drive the app as a user would\n  help      print this text\n";

#[derive(Debug)]
struct Instrument {
    environment: Vec<(String, String)>,
    target: String,
}

impl Instrument {
    fn wrap(&self, step: Step) -> Step {
        let base = step.with_env("CARGO_TARGET_DIR", &self.target);
        self.environment.iter().fold(base, |wrapped, (key, value)| wrapped.with_env(key, value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Task {
    Check,
    Coverage,
    Gate,
    Help,
    Smoke,
}

fn announce(out: &mut dyn Write, name: &str) -> Result<(), String> {
    writeln!(out, "==> {name}").map_err(|error| error.to_string())
}

fn cargo(name: &str, args: &[&str]) -> Step {
    Step::new(name, "cargo", args)
}

fn checks(shell: &mut dyn Shell, root: &Path, out: &mut dyn Write) -> Result<(), String> {
    run_all(shell, out, &[cargo("format", &["fmt", "--all", "--check"])])?;
    announce(out, "source checks")?;
    let findings = code::check(root)?;
    if !findings.is_empty() {
        let lines: Vec<String> = findings.iter().map(ToString::to_string).collect();
        return Err(format!("source checks failed:\n{}", lines.join("\n")));
    }
    run_all(
        shell,
        out,
        &[cargo(
            "lint",
            &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
        )],
    )
}

fn coverage(shell: &mut dyn Shell, root: &Path, out: &mut dyn Write) -> Result<(), String> {
    announce(out, "coverage environment")?;
    let target = root.join(COVERAGE_TARGET);
    let target_text = target.display().to_string();
    let listing = shell.capture(
        &cargo("coverage environment", &["llvm-cov", "show-env"])
            .with_env("CARGO_TARGET_DIR", &target_text),
    )?;
    let instrument = Instrument { environment: parse_environment(&listing), target: target_text };
    mark_cache_dir(&target)?;
    let home = fresh_dir(&gate_dir(root, "home"))?;
    let steps = [
        cargo("coverage clean", &["llvm-cov", "clean", "--workspace"]),
        cargo("coverage build", &["build", "--workspace", "--locked", "--bins"]),
        tests_step(&home),
    ];
    run_all(shell, out, &steps.map(|step| instrument.wrap(step)))?;
    announce(out, "smoke (instrumented)")?;
    let binaries = target.join("debug");
    let workspace = fresh_dir(&gate_dir(root, "smoke"))?;
    smoke::run(shell, &binaries.join("everything.exe"), Path::new(&workspace), &|step| {
        instrument.wrap(step)
    })?;
    let xtask = binaries.join("xtask.exe").display().to_string();
    drop(shell.capture(&instrument.wrap(Step::new(
        "xtask help (instrumented)",
        &xtask,
        &["help"],
    )))?);
    run_all(shell, out, &[instrument.wrap(cargo("coverage report", &REPORT_ARGS))])
}

fn dependencies(shell: &mut dyn Shell, out: &mut dyn Write) -> Result<(), String> {
    run_all(
        shell,
        out,
        &[
            Step::new("unused dependencies", "cargo-machete", &[]),
            cargo(
                "dependency policy",
                &["deny", "--locked", "check", "bans", "licenses", "sources"],
            ),
            Step::new("ci lint", "actionlint", &[]),
            Step::new("ci security", "zizmor", &["--offline", ".github"]),
            Step::new("secret scan", "gitleaks", &["dir", ".", "--no-banner", "--redact"]),
        ],
    )
}

pub(crate) fn execute(
    task: Task,
    shell: &mut dyn Shell,
    root: &Path,
    out: &mut dyn Write,
) -> Result<(), String> {
    match task {
        Task::Help => out.write_all(USAGE.as_bytes()).map_err(|error| error.to_string()),
        Task::Check => checks(shell, root, out),
        Task::Coverage => coverage(shell, root, out),
        Task::Smoke => {
            run_all(shell, out, &[cargo("build", &["build", "-p", "everything", "--locked"])])?;
            let workspace = fresh_dir(&root.join("target").join("gate").join("smoke"))?;
            smoke::run(
                shell,
                &root.join("target").join("debug").join("everything.exe"),
                Path::new(&workspace),
                &identity,
            )
        }
        Task::Gate => {
            checks(shell, root, out)?;
            dependencies(shell, out)?;
            coverage(shell, root, out)?;
            package(shell, root, out)
        }
    }
}

fn fresh_dir(path: &Path) -> Result<String, String> {
    if path.exists() {
        fs::remove_dir_all(path).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    fs::create_dir_all(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path.display().to_string())
}

pub(crate) fn main<I>(
    arguments: I,
    shell: &mut dyn Shell,
    root: &Path,
    out: &mut dyn Write,
) -> ExitCode
where
    I: IntoIterator<Item = String>,
{
    let outcome = parse(arguments).and_then(|task| execute(task, shell, root, out));
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let written = writeln!(out, "error: {message}");
            if written.is_ok() { ExitCode::FAILURE } else { ExitCode::from(2) }
        }
    }
}

fn package(shell: &mut dyn Shell, root: &Path, out: &mut dyn Write) -> Result<(), String> {
    run_all(
        shell,
        out,
        &[cargo("release build", &["build", "--release", "--locked", "-p", "everything"])],
    )?;
    announce(out, "package")?;
    let staging =
        Path::new(&fresh_dir(&root.join("target").join("gate").join("package"))?).to_path_buf();
    let exe = staging.join("everything.exe");
    let _bytes = fs::copy(root.join("target").join("release").join("everything.exe"), &exe)
        .map_err(|error| format!("copy the release build: {error}"))?;
    smoke::run(shell, &exe, &staging, &identity)
}

pub(crate) fn parse<I>(arguments: I) -> Result<Task, String>
where
    I: IntoIterator<Item = String>,
{
    let mut rest = arguments.into_iter();
    let task = match rest.next().as_deref() {
        Some("gate") => Task::Gate,
        Some("check") => Task::Check,
        Some("coverage") => Task::Coverage,
        Some("smoke") => Task::Smoke,
        Some("help" | "--help" | "-h") | None => Task::Help,
        Some(other) => return Err(format!("unknown task: {other}\n\n{USAGE}")),
    };
    rest.next().map_or(Ok(task), |extra| Err(format!("unexpected argument: {extra}")))
}

pub(crate) fn parse_environment(listing: &str) -> Vec<(String, String)> {
    listing
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| {
            (key.trim().to_owned(), value.trim().trim_matches(['"', '\'']).to_owned())
        })
        .collect()
}

const fn identity(step: Step) -> Step {
    step
}

fn mark_cache_dir(target: &Path) -> Result<(), String> {
    let tag = target.join("CACHEDIR.TAG");
    let problem =
        |error: io::Error| format!("could not mark {} as a cache: {error}", tag.display());
    fs::create_dir_all(target).map_err(problem)?;
    File::create(&tag).and_then(|mut file| file.write_all(CACHE_TAG.as_bytes())).map_err(problem)
}

fn gate_dir(root: &Path, name: &str) -> PathBuf {
    root.join("target").join("gate").join(name)
}

fn tests_step(home: &str) -> Step {
    ["APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME"]
        .iter()
        .fold(cargo("tests", &["nextest", "run", "--workspace", "--locked"]), |step, key| {
            step.with_env(key, home)
        })
        .with_env("PROPTEST_RNG_SEED", PROPTEST_SEED)
        .with_env("PROPTEST_DISABLE_FAILURE_PERSISTENCE", "1")
}

fn run_all(shell: &mut dyn Shell, out: &mut dyn Write, steps: &[Step]) -> Result<(), String> {
    for step in steps {
        announce(out, step.name())?;
        shell.run(step)?;
    }
    Ok(())
}
