use core::hash::BuildHasher as _;
use std::fs::{self, File};
use std::hash::RandomState;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::code;
use crate::config::{COVERAGE_TOOLCHAIN, REDISTRIBUTABLE_DLLS};
use crate::pe;
use crate::runner::{Shell, Step};
use crate::{lcov, secrets, smoke};

#[cfg(test)]
mod tests;

const CACHE_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# Build output of the gate's coverage run; cargo clean may delete it.\n";
const COVERAGE_TARGET: &str = "target/coverage";
const PROPTEST_SEED: &str = "20261209";
const BRANCH_REPORT_ARGS: [&str; 3] = ["llvm-cov", "report", "--lcov"];
const REPORT_ARGS: [&str; 7] = [
    "llvm-cov",
    "report",
    "--fail-under-lines",
    "100",
    "--fail-under-functions",
    "100",
    "--show-missing-lines",
];
const USAGE: &str = "Usage: cargo xtask <task>\n\n  gate        run every check; exits non-zero if any fails\n  check       run format, source and lint checks only\n  coverage    run the tests and the smoke under coverage\n  properties  run the tests with a fresh random property test seed\n  smoke       build and drive the app as a user would\n  help        print this text\n";

#[derive(Debug)]
struct Instrument {
    environment: Vec<(String, String)>,
    target: String,
}

impl Instrument {
    fn wrap(&self, step: Step) -> Step {
        let base = step
            .with_env("CARGO_TARGET_DIR", &self.target)
            .with_env("RUSTUP_TOOLCHAIN", COVERAGE_TOOLCHAIN);
        self.environment.iter().fold(base, |wrapped, (key, value)| wrapped.with_env(key, value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Task {
    Check,
    Coverage,
    Gate,
    Help,
    Properties,
    Smoke,
}

fn announce(out: &mut dyn Write, name: &str) -> Result<(), String> {
    writeln!(out, "==> {name}").map_err(|error| error.to_string())
}

fn cargo(name: &str, args: &[&str]) -> Step {
    Step::new(name, "cargo", args)
}

fn checks(shell: &mut dyn Shell, root: &Path, out: &mut dyn Write) -> Result<(), String> {
    run_all(
        shell,
        out,
        &[
            cargo("format", &["fmt", "--all", "--check"]),
            Step::new("format other files", "dprint", &["check"]),
        ],
    )?;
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
    run_all(shell, out, &[toolchain_step()])?;
    announce(out, "coverage environment")?;
    let target = root.join(COVERAGE_TARGET);
    let target_text = target.display().to_string();
    let listing = shell.capture(&environment_step(&target_text))?;
    let instrument = Instrument { environment: parse_environment(&listing), target: target_text };
    mark_cache_dir(&target)?;
    let steps = [
        cargo("coverage clean", &["llvm-cov", "clean", "--workspace"]),
        cargo("coverage build", &["build", "--workspace", "--locked", "--bins"]),
        tests_step("coverage tests", PROPTEST_SEED),
    ];
    run_all(shell, out, &steps.map(|step| instrument.wrap(step)))?;
    instrumented_smoke(shell, root, out, &instrument)?;
    run_all(shell, out, &[instrument.wrap(cargo("coverage report", &REPORT_ARGS))])?;
    announce(out, "branch coverage")?;
    let report = shell.capture(&instrument.wrap(cargo("branch coverage", &BRANCH_REPORT_ARGS)))?;
    lcov::every_branch_taken(&report, root)
}

fn instrumented_smoke(
    shell: &mut dyn Shell,
    root: &Path,
    out: &mut dyn Write,
    instrument: &Instrument,
) -> Result<(), String> {
    announce(out, "smoke (instrumented)")?;
    let binaries = Path::new(&instrument.target).join("debug");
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
    Ok(())
}

fn dependencies(shell: &mut dyn Shell, root: &Path, out: &mut dyn Write) -> Result<(), String> {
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
        ],
    )?;
    let tracked =
        shell.capture(&Step::new("tracked files", "git", &["ls-files", "-z", "--cached"]))?;
    let staging = fresh_dir(&gate_dir(root, "secrets"))?;
    secrets::stage(&tracked, root, Path::new(&staging))?;
    let scan = ["dir", &staging, "--no-banner", "--redact"];
    run_all(shell, out, &[Step::new("secret scan", "gitleaks", &scan)])
}

fn fresh_seed() -> u64 {
    RandomState::new().hash_one(PROPTEST_SEED)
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
        Task::Properties => properties(shell, out),
        Task::Smoke => debug_smoke(shell, root, out),
        Task::Gate => {
            checks(shell, root, out)?;
            dependencies(shell, root, out)?;
            run_all(shell, out, &[tests_step("tests", PROPTEST_SEED)])?;
            coverage(shell, root, out)?;
            package(shell, root, out)
        }
    }
}

fn properties(shell: &mut dyn Shell, out: &mut dyn Write) -> Result<(), String> {
    let seed = fresh_seed().to_string();
    announce(out, &format!("property tests with PROPTEST_RNG_SEED={seed}"))?;
    shell.run(&tests_step("tests", &seed))
}

fn debug_smoke(shell: &mut dyn Shell, root: &Path, out: &mut dyn Write) -> Result<(), String> {
    run_all(shell, out, &[cargo("build", &["build", "-p", "everything", "--locked"])])?;
    let workspace = fresh_dir(&root.join("target").join("gate").join("smoke"))?;
    smoke::run(
        shell,
        &root.join("target").join("debug").join("everything.exe"),
        Path::new(&workspace),
        &identity,
    )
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
    let problem = |error: io::Error| format!("copy the release build: {error}");
    let release = root.join("target").join("release").join("everything.exe");
    let built = fs::copy(&release, &exe).and_then(|_bytes| fs::read(&release)).map_err(problem)?;
    portable(&built)?;
    if !pe::has_icon(&built).map_err(|error| format!("the release build: {error}"))? {
        return Err(
            "the release build has no icon for Explorer; the build script links it".to_owned()
        );
    }
    smoke::run(shell, &exe, &staging, &identity)
}

fn portable(exe: &[u8]) -> Result<(), String> {
    let imports = pe::imported_dlls(exe).map_err(|error| format!("the release build: {error}"))?;
    let redistributable: Vec<String> = imports
        .into_iter()
        .filter(|dll| {
            let name = dll.to_ascii_lowercase();
            REDISTRIBUTABLE_DLLS.iter().any(|prefix| name.starts_with(prefix))
        })
        .collect();
    if redistributable.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the release build imports {}, which a clean Windows lacks; link the C runtime statically",
            redistributable.join(", ")
        ))
    }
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
        Some("properties") => Task::Properties,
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

// The steps that measure coverage: on the pinned nightly, counting branches.
fn environment_step(target: &str) -> Step {
    cargo("coverage environment", &["llvm-cov", "show-env", "--branch"])
        .with_env("CARGO_TARGET_DIR", target)
        .with_env("RUSTUP_TOOLCHAIN", COVERAGE_TOOLCHAIN)
}

fn tests_step(name: &str, seed: &str) -> Step {
    cargo(name, &["nextest", "run", "--workspace", "--locked"])
        .with_env("PROPTEST_RNG_SEED", seed)
        .with_env("PROPTEST_DISABLE_FAILURE_PERSISTENCE", "1")
}

fn toolchain_step() -> Step {
    let install = ["toolchain", "install", COVERAGE_TOOLCHAIN, "--profile", "minimal"];
    let args: Vec<&str> = install.into_iter().chain(["--component", "llvm-tools"]).collect();
    Step::new("coverage toolchain", "rustup", &args)
}

fn run_all(shell: &mut dyn Shell, out: &mut dyn Write, steps: &[Step]) -> Result<(), String> {
    for step in steps {
        announce(out, step.name())?;
        shell.run(step)?;
    }
    Ok(())
}
