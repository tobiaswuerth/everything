use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;

use super::windir;

#[cfg(test)]
mod tests;

const CANDIDATES: [(&str, &[&str]); 6] = [
    ("Segoe UI", &["segoeui.ttf"]),
    ("Segoe UI Symbol", &["seguisym.ttf"]),
    ("Microsoft YaHei", &["msyh.ttc", "msyh.ttf"]),
    ("Yu Gothic", &["YuGothR.ttc"]),
    ("Malgun Gothic", &["malgun.ttf"]),
    ("Nirmala UI", &["Nirmala.ttc", "Nirmala.ttf"]),
];

#[derive(Debug)]
pub(crate) struct FontFile {
    bytes: Vec<u8>,
    name: &'static str,
}

impl FontFile {
    pub(crate) fn into_parts(self) -> (&'static str, Vec<u8>) {
        (self.name, self.bytes)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Fonts {
    files: Vec<FontFile>,
    problems: Vec<String>,
}

impl Fonts {
    pub(crate) fn into_parts(self) -> (Vec<FontFile>, Option<String>) {
        let message = (!self.problems.is_empty())
            .then(|| format!("could not read fonts: {}", self.problems.join(", ")));
        (self.files, message)
    }
}

pub(crate) fn load(dir: &Path) -> Fonts {
    let mut fonts = Fonts::default();
    for (name, files) in CANDIDATES {
        for file in files {
            match fs::read(dir.join(file)) {
                Ok(bytes) => {
                    fonts.files.push(FontFile { bytes, name });
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => fonts.problems.push(format!("{file} ({error})")),
            }
        }
    }
    fonts
}

fn fonts_in(windir: Option<OsString>) -> Fonts {
    windir::folder(windir).map_or_else(
        |problem| Fonts { files: Vec::new(), problems: vec![problem] },
        |windows| load(&windows.join("Fonts")),
    )
}

pub(crate) fn windows_fonts() -> Fonts {
    fonts_in(env::var_os("WINDIR"))
}
