use core::time::Duration;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::Path;

use crate::runner::{Shell, Step};

#[cfg(test)]
mod tests;

const ATTEMPTS: u32 = 60;
const CLOSE_GRACE: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(200);
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) type Adapt<'adapt> = &'adapt dyn Fn(Step) -> Step;

fn command_line(shell: &mut dyn Shell, exe: &str, adapt: Adapt<'_>) -> Result<(), String> {
    let version = shell.capture(&adapt(Step::new("smoke: --version", exe, &["--version"])))?;
    let expected = format!("everything {VERSION}\n");
    if version != expected {
        return Err(format!("--version printed {version:?} instead of {expected:?}"));
    }
    let help = shell.capture(&adapt(Step::new("smoke: --help", exe, &["--help"])))?;
    if !help.starts_with("Usage: everything") {
        return Err(format!("--help printed {help:?}"));
    }
    if shell.capture(&adapt(Step::new("smoke: unknown argument", exe, &["--bogus"]))).is_ok() {
        return Err("an unknown argument must fail".to_owned());
    }
    if shell
        .capture(&adapt(Step::new("smoke: no APPDATA", exe, &[]).without_env("APPDATA")))
        .is_ok()
    {
        return Err("starting without APPDATA must fail".to_owned());
    }
    Ok(())
}

fn prepare(workspace: &Path) -> Result<String, String> {
    let home = workspace.join("home");
    let data = workspace.join("data");
    let settings = home.join("everything-index");
    let io = |error: io::Error| format!("could not prepare the smoke fixture: {error}");
    fs::create_dir_all(&settings).map_err(io)?;
    fs::create_dir_all(data.join("docs")).map_err(io)?;
    drop(File::create(data.join("docs").join("report.txt")).map_err(io)?);
    let toml = format!("roots = ['{}']\n", data.display());
    drop(File::create(settings.join(".everything-index")).map_err(io)?);
    File::create(settings.join("settings.toml"))
        .and_then(|mut file| file.write_all(toml.as_bytes()))
        .map_err(io)?;
    Ok(home.display().to_string())
}

pub(crate) fn run(
    shell: &mut dyn Shell,
    exe: &Path,
    workspace: &Path,
    adapt: Adapt<'_>,
) -> Result<(), String> {
    let program = exe.display().to_string();
    command_line(shell, &program, adapt)?;
    let home = prepare(workspace)?;
    let start =
        |name: &str| adapt(Step::new(name, &program, &["--hidden"]).with_env("APPDATA", &home));
    let first = shell.launch(&start("smoke: window"))?;
    let second = match shell.launch(&start("smoke: second start")) {
        Ok(pid) => pid,
        Err(error) => {
            let _killed = shell.kill(first);
            return Err(error);
        }
    };
    let running = single(shell, first, second)?;
    window(shell, running)
}

// Of two starts for one data folder, whichever comes second leaves at once; the other keeps
// running and is returned.
fn single(shell: &mut dyn Shell, first: u32, second: u32) -> Result<u32, String> {
    for _attempt in 0..ATTEMPTS {
        for (leaving, staying) in [(second, first), (first, second)] {
            match shell.wait(leaving, POLL) {
                Some(0_i32) => return Ok(staying),
                Some(code) => {
                    let _killed = shell.kill(staying);
                    return Err(format!(
                        "a start for the same data folder exited with code {code}"
                    ));
                }
                None => {}
            }
        }
    }
    let _first = shell.kill(first);
    let _second = shell.kill(second);
    Err("two starts for the same data folder both kept running".to_owned())
}

// An app asked to close may need longer than the grace to exit (an instrumented build writes its
// profile first), and by the next attempt its window is gone: its exit still answers the ask.
fn window(shell: &mut dyn Shell, pid: u32) -> Result<(), String> {
    let mut shown = false;
    for _attempt in 0..ATTEMPTS {
        let asked = shell.close(pid);
        shown = shown || asked;
        let waited = if asked { CLOSE_GRACE } else { POLL };
        match shell.wait(pid, waited) {
            Some(0_i32) if shown => return Ok(()),
            Some(code) if shown => return Err(format!("the window closed with exit code {code}")),
            Some(code) => {
                return Err(format!("the app exited with code {code} before showing a window"));
            }
            None => {}
        }
    }
    let _killed = shell.kill(pid);
    Err("the window did not close when asked".to_owned())
}
