use core::time::Duration;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::runner::{Shell, Step};

#[derive(Debug, Default)]
pub(crate) struct FakeShell {
    calls: Vec<String>,
    close_after: usize,
    closes: usize,
    early_exit: Option<i32>,
    exit_code: Option<i32>,
    failing: Vec<String>,
    outputs: HashMap<String, String>,
}

impl FakeShell {
    pub(crate) fn calls(&self) -> &[String] {
        &self.calls
    }

    pub(crate) fn early_exit(mut self, code: i32) -> Self {
        self.early_exit = Some(code);
        self
    }

    pub(crate) fn failing(mut self, name: &str) -> Self {
        self.failing.push(name.to_owned());
        self
    }

    fn outcome(&mut self, kind: &str, step: &Step) -> Result<String, String> {
        self.calls.push(format!("{kind} {}", step.name()));
        if self.failing.iter().any(|name| name == step.name()) {
            Err(format!("{} failed", step.name()))
        } else {
            Ok(self.outputs.get(step.name()).cloned().unwrap_or_default())
        }
    }

    pub(crate) fn output(mut self, name: &str, text: &str) -> Self {
        let _previous = self.outputs.insert(name.to_owned(), text.to_owned());
        self
    }

    pub(crate) fn smoke_ready() -> Self {
        Self::default()
            .output("smoke: --version", &format!("everything {}\n", env!("CARGO_PKG_VERSION")))
            .output("smoke: --help", "Usage: everything [--help | --version]\n")
            .failing("smoke: unknown argument")
            .failing("smoke: no APPDATA")
            .window(2, Some(0))
    }

    pub(crate) const fn window(mut self, close_after: usize, exit_code: Option<i32>) -> Self {
        self.close_after = close_after;
        self.exit_code = exit_code;
        self
    }
}

impl Shell for FakeShell {
    fn capture(&mut self, step: &Step) -> Result<String, String> {
        self.outcome("capture", step)
    }

    fn close(&mut self, _pid: u32) -> bool {
        self.calls.push("close".to_owned());
        self.closes = self.closes.saturating_add(1);
        self.closes > self.close_after
    }

    fn kill(&mut self, _pid: u32) -> bool {
        self.calls.push("kill".to_owned());
        true
    }

    fn launch(&mut self, step: &Step) -> Result<u32, String> {
        self.outcome("launch", step).map(|_| 7)
    }

    fn run(&mut self, step: &Step) -> Result<(), String> {
        self.outcome("run", step).map(drop)
    }

    fn wait(&mut self, _pid: u32, _timeout: Duration) -> Option<i32> {
        if self.closes > self.close_after { self.exit_code } else { self.early_exit }
    }
}

pub(crate) fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("files have a folder")).expect("create folder");
    let mut file = fs::File::create(path).expect("create file");
    io::Write::write_all(&mut file, bytes).expect("write file");
}
