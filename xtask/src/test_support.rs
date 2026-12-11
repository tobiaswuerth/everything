use core::time::Duration;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::runner::{Shell, Step};

const HEADERS: [(usize, &[u8]); 9] = [
    (0, b"MZ"),
    (0x3C, &[64, 0, 0, 0]),
    (64, b"PE\0\0"),
    (70, &[1, 0]),
    (84, &[240, 0]),
    (88, &[0x0B, 0x02]),
    (336, &[0, 0x10, 0, 0]),
    (340, &[0, 0x10, 0, 0]),
    (348, &[0, 0x02, 0, 0]),
];
const FIRST_PID: u32 = 7;
const IMAGE_SIZE: usize = 0x1200;
const RESOURCES_RVA: u32 = 0x1300;
const SECTION_FILE_OFFSET: usize = 0x200;
const SECTION_RVA: u32 = 0x1000;

#[derive(Debug, Default)]
pub(crate) struct FakeShell {
    calls: Vec<String>,
    close_after: usize,
    closes: usize,
    early_exit: Option<i32>,
    exit_code: Option<i32>,
    failing: Vec<String>,
    launches: u32,
    lingering: bool,
    outputs: HashMap<String, String>,
    second: Option<i32>,
}

impl FakeShell {
    pub(crate) fn calls(&self) -> &[String] {
        &self.calls
    }

    pub(crate) fn failing(mut self, name: &str) -> Self {
        self.failing.push(name.to_owned());
        self
    }

    pub(crate) fn output(mut self, name: &str, text: &str) -> Self {
        let _previous = self.outputs.insert(name.to_owned(), text.to_owned());
        self
    }

    pub(crate) const fn window(
        mut self,
        close_after: usize,
        exit_code: Option<i32>,
        early_exit: Option<i32>,
    ) -> Self {
        self.close_after = close_after;
        self.exit_code = exit_code;
        self.early_exit = early_exit;
        self
    }
}

impl Shell for FakeShell {
    fn capture(&mut self, step: &Step) -> Result<String, String> {
        answer(self, "capture", step)
    }

    fn close(&mut self, _pid: u32) -> bool {
        self.calls.push("close".to_owned());
        self.closes = self.closes.saturating_add(1);
        let gone = self.lingering && self.closes > self.close_after.saturating_add(1);
        self.closes > self.close_after && !gone
    }

    fn kill(&mut self, _pid: u32) -> bool {
        self.calls.push("kill".to_owned());
        true
    }

    fn launch(&mut self, step: &Step) -> Result<u32, String> {
        let pid = FIRST_PID.saturating_add(self.launches);
        let _output = answer(self, "launch", step)?;
        self.launches = self.launches.saturating_add(1);
        Ok(pid)
    }

    fn run(&mut self, step: &Step) -> Result<(), String> {
        answer(self, "run", step).map(drop)
    }

    fn wait(&mut self, pid: u32, _timeout: Duration) -> Option<i32> {
        if pid != FIRST_PID {
            return self.second;
        }
        let exiting = self.lingering && self.closes == self.close_after.saturating_add(1);
        if exiting {
            None
        } else if self.closes > self.close_after {
            self.exit_code
        } else {
            self.early_exit
        }
    }
}

// How the second app started for one data folder ends: None keeps it running.
pub(crate) const fn second_start(mut shell: FakeShell, exit_code: Option<i32>) -> FakeShell {
    shell.second = exit_code;
    shell
}

pub(crate) const fn lingering(mut shell: FakeShell) -> FakeShell {
    shell.lingering = true;
    shell
}

fn answer(shell: &mut FakeShell, kind: &str, step: &Step) -> Result<String, String> {
    shell.calls.push(format!("{kind} {}", step.name()));
    if shell.failing.iter().any(|name| name == step.name()) {
        Err(format!("{} failed", step.name()))
    } else {
        Ok(shell.outputs.get(step.name()).cloned().unwrap_or_default())
    }
}

// A 64-bit executable that imports the given DLLs and holds resources of the given numbered types.
pub(crate) fn executable(imports: &[&str], delayed: &[&str], resources: &[u32]) -> Vec<u8> {
    let mut image = vec![0_u8; IMAGE_SIZE];
    for (offset, bytes) in HEADERS {
        put(&mut image, offset, bytes);
    }
    let mut names = 0x1400_u32;
    for (directory, table, stride, name_at, dlls) in
        [(208, 0x1000_u32, 20, 12, imports), (304, 0x1100, 32, 4, delayed)]
    {
        if dlls.is_empty() {
            continue;
        }
        put(&mut image, directory, &table.to_le_bytes());
        let entries = (file_offset(table).saturating_add(name_at)..).step_by(stride);
        for (dll, entry) in dlls.iter().zip(entries) {
            put(&mut image, entry, &names.to_le_bytes());
            put(&mut image, file_offset(names), dll.as_bytes());
            let length = u32::try_from(dll.len()).expect("short names");
            names = names.saturating_add(length).saturating_add(1);
        }
    }
    if !resources.is_empty() {
        put(&mut image, 216, &RESOURCES_RVA.to_le_bytes());
        let root = file_offset(RESOURCES_RVA);
        let count = u16::try_from(resources.len()).expect("a few");
        put(&mut image, root.saturating_add(14), &count.to_le_bytes());
        for (entry, kind) in resources.iter().enumerate() {
            let at = root.saturating_add(16).saturating_add(entry.saturating_mul(8));
            put(&mut image, at, &kind.to_le_bytes());
        }
    }
    image
}

fn file_offset(rva: u32) -> usize {
    let inside = usize::try_from(rva.saturating_sub(SECTION_RVA)).expect("fits");
    inside.saturating_add(SECTION_FILE_OFFSET)
}

fn put(image: &mut [u8], offset: usize, bytes: &[u8]) {
    image[offset..][..bytes.len()].copy_from_slice(bytes);
}

pub(crate) fn smoke_ready() -> FakeShell {
    let shell = FakeShell::default()
        .output("smoke: --version", &format!("everything {}\n", env!("CARGO_PKG_VERSION")))
        .output("smoke: --help", "Usage: everything [--help | --version]\n")
        .failing("smoke: unknown argument")
        .failing("smoke: no APPDATA")
        .output("branch coverage", "SF:src.rs\nBRDA:3,0,0,1\nBRDA:3,0,1,2\nend_of_record\n")
        .window(2, Some(0_i32), None);
    second_start(shell, Some(0_i32))
}

pub(crate) fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("files have a folder")).expect("create folder");
    let mut file = fs::File::create(path).expect("create file");
    io::Write::write_all(&mut file, bytes).expect("write file");
}
