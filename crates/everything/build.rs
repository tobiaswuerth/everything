// Gives everything.exe the icon its window shows, so Explorer shows it too.

// The window's drawing and the resource writer, as the app holds them; their test modules are
// compiled for the app's tests only.
#[path = "src/ui/icon.rs"]
mod icon;
#[path = "src/ui/icon/resource.rs"]
mod resource;

use core::error::Error;
use std::env;
use std::fs::File;
use std::io::{self, Write as _};
use std::path::PathBuf;

// Every scale draws each pixel of the 32 by 32 drawing as a sharp square, up to 256 pixels.
const SCALES: [u32; 4] = [1, 2, 4, 8];

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("cargo sets OUT_DIR")?).join("icon.res");
    let resources = resource::icon_resources(&icon::rgba(), icon::SIDE, &SCALES);
    File::create(&out)?.write_all(&resources)?;
    let mut cargo = io::stdout();
    writeln!(cargo, "cargo::rustc-link-arg-bins={}", out.display())?;
    writeln!(cargo, "cargo::rerun-if-changed=src/ui/icon.rs")?;
    writeln!(cargo, "cargo::rerun-if-changed=src/ui/icon/resource.rs")?;
    Ok(())
}
