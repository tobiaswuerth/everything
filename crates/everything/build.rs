// Gives everything.exe the icon its window shows, so Explorer shows it too.
use core::error::Error;
use std::env;
use std::fs::File;
use std::io::{self, Write as _};
use std::path::PathBuf;

use everything_icon::{drawing, resource};

// Every scale draws each pixel of the 32 by 32 drawing as a sharp square, up to 256 pixels.
const SCALES: [u32; 4] = [1, 2, 4, 8];

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("cargo sets OUT_DIR")?).join("icon.res");
    let resources = resource::icon_resources(&drawing::rgba(), drawing::SIDE, &SCALES);
    File::create(&out)?.write_all(&resources)?;
    let mut cargo = io::stdout();
    writeln!(cargo, "cargo::rustc-link-arg-bins={}", out.display())?;
    // The script runs again when it changes or is rebuilt for a changed icon crate.
    writeln!(cargo, "cargo::rerun-if-changed=build.rs")?;
    Ok(())
}
