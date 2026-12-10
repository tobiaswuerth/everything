use core::time::Duration;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[cfg(test)]
mod tests;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FAILURE_TAIL_LINES: usize = 40;
const WARNING_MARKS: [&str; 2] = ["warning:", "warning["];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    args: Vec<String>,
    env: Vec<(String, Option<String>)>,
    name: String,
    program: String,
}

impl Step {
    fn command(&self, root: &Path) -> Command {
        let mut command = hidden(&self.program);
        let _: &mut Command = command.args(&self.args).current_dir(root);
        for (key, value) in &self.env {
            let _: &mut Command = match value {
                Some(text) => command.env(key, text),
                None => command.env_remove(key),
            };
        }
        command
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn new(name: &str, program: &str, args: &[&str]) -> Self {
        Self {
            args: args.iter().map(|&arg| arg.to_owned()).collect(),
            env: Vec::new(),
            name: name.to_owned(),
            program: program.to_owned(),
        }
    }

    pub(crate) fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_owned(), Some(value.to_owned())));
        self
    }

    pub(crate) fn without_env(mut self, key: &str) -> Self {
        self.env.push((key.to_owned(), None));
        self
    }
}

pub(crate) trait Shell {
    fn capture(&mut self, step: &Step) -> Result<String, String>;
    fn close(&mut self, pid: u32) -> bool;
    fn kill(&mut self, pid: u32) -> bool;
    fn launch(&mut self, step: &Step) -> Result<u32, String>;
    fn run(&mut self, step: &Step) -> Result<(), String>;
    fn wait(&mut self, pid: u32, timeout: Duration) -> Option<i32>;
}

#[derive(Debug)]
pub(crate) struct SystemShell {
    logs: PathBuf,
    root: PathBuf,
    waiting: HashMap<u32, Receiver<i32>>,
}

impl SystemShell {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            logs: root.join("target").join("gate").join("logs"),
            root: root.to_path_buf(),
            waiting: HashMap::new(),
        }
    }
}

impl Shell for SystemShell {
    fn capture(&mut self, step: &Step) -> Result<String, String> {
        let output =
            step.command(&self.root).output().map_err(|error| spawn_error(step, &error))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            Ok(stdout)
        } else {
            Err(format!(
                "{} failed: {}{}",
                step.name,
                stdout,
                String::from_utf8_lossy(&output.stderr)
            ))
        }
    }

    fn close(&mut self, pid: u32) -> bool {
        taskkill(&["/PID", &pid.to_string()])
    }

    fn kill(&mut self, pid: u32) -> bool {
        taskkill(&["/F", "/T", "/PID", &pid.to_string()])
    }

    fn launch(&mut self, step: &Step) -> Result<u32, String> {
        let mut child = step
            .command(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| spawn_error(step, &error))?;
        let pid = child.id();
        let (sender, receiver) = mpsc::channel();
        let _waiter = thread::spawn(move || {
            let code = child.wait().ok().and_then(|status| status.code()).unwrap_or(-1_i32);
            sender.send(code).ok()
        });
        let _previous = self.waiting.insert(pid, receiver);
        Ok(pid)
    }

    fn run(&mut self, step: &Step) -> Result<(), String> {
        let describe = |error: io::Error| error.to_string();
        fs::create_dir_all(&self.logs).map_err(describe)?;
        let log = self.logs.join(format!("{}.log", step.name.replace([' ', ':', '/'], "-")));
        let (file, copy) = File::create(&log)
            .and_then(|file| file.try_clone().map(|copy| (file, copy)))
            .map_err(describe)?;
        let status = step
            .command(&self.root)
            .stdout(file)
            .stderr(copy)
            .status()
            .map_err(|error| spawn_error(step, &error))?;
        let bytes = fs::read(&log).map_err(describe)?;
        let text = String::from_utf8_lossy(&bytes);
        verdict(step, status.success(), &text)
            .map_err(|reason| format!("{reason}; log: {}", log.display()))
    }

    fn wait(&mut self, pid: u32, timeout: Duration) -> Option<i32> {
        let receiver = self.waiting.get(&pid)?;
        receiver.recv_timeout(timeout).ok()
    }
}

pub(crate) fn has_warnings(log: &str) -> bool {
    log.lines().any(|line| {
        WARNING_MARKS.iter().any(|mark| {
            line.as_bytes()
                .get(..mark.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(mark.as_bytes()))
        })
    })
}

fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    let _: &mut Command = command.creation_flags(CREATE_NO_WINDOW);
    command
}

fn spawn_error(step: &Step, error: &io::Error) -> String {
    format!("{} could not start {}: {error}; install it and retry", step.name, step.program)
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(FAILURE_TAIL_LINES);
    lines.get(start..).unwrap_or_default().join("\n")
}

fn taskkill(arguments: &[&str]) -> bool {
    hidden("taskkill").args(arguments).output().is_ok_and(|output| output.status.success())
}

pub(crate) fn verdict(step: &Step, success: bool, log: &str) -> Result<(), String> {
    if !success {
        Err(format!("{} failed:\n{}", step.name, tail(log)))
    } else if has_warnings(log) {
        Err(format!("{} printed warnings, which fail the gate:\n{}", step.name, tail(log)))
    } else {
        Ok(())
    }
}
