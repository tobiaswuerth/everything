// Branch counting is unstable in rustc, so coverage runs on a nightly pinned by date and changed
// only on purpose; the tests also run on the supported stable toolchain.
pub(crate) const COVERAGE_TOOLCHAIN: &str = "nightly-2026-12-01";
pub(crate) const MAX_COMPLEXITY: usize = 10;
pub(crate) const MAX_FILE_LINES: usize = 400;
pub(crate) const MAX_METHODS_PER_TYPE: usize = 10;
pub(crate) const MAX_PARAMETERS: usize = 5;
pub(crate) const MAX_STATEMENTS: usize = 50;
pub(crate) const MIN_DUPLICATE_STATEMENTS: usize = 4;
pub(crate) const DUPLICATE_WINDOW: usize = 6;

pub(crate) const REDISTRIBUTABLE_DLLS: [&str; 5] =
    ["concrt", "msvcp", "vccorlib", "vcomp", "vcruntime"];

pub(crate) const SOURCE_ROOTS: [&str; 3] =
    ["crates/everything/src", "crates/icon/src", "xtask/src"];
// Sources outside those folders: a build script.
pub(crate) const SOURCE_FILES: [&str; 1] = ["crates/everything/build.rs"];
pub(crate) const LAYERED_ROOT: &str = "crates/everything/src";

pub(crate) const LAYERS: [(&str, &[&str]); 5] = [
    ("domain", &["domain"]),
    ("system", &["domain", "system"]),
    ("app", &["domain", "system", "app"]),
    ("ui", &["domain", "system", "app", "ui"]),
    ("cli", &["system", "ui", "cli"]),
];
pub(crate) const CRATE_ROOTS: [&str; 2] = ["main.rs", "lib.rs"];

pub(crate) const PURE_LAYER: &str = "domain";
pub(crate) const UNSAFE_FENCE: &str = "crates/everything/src/system/win32";
pub(crate) const IO_PATHS: [&str; 7] =
    ["std::env", "std::fs", "std::io", "std::net", "std::os", "std::process", "std::thread"];
pub(crate) const CLOCK_READS: [&str; 4] =
    ["Instant::elapsed", "Instant::now", "SystemTime::elapsed", "SystemTime::now"];
pub(crate) const CLOCK_METHODS: [&str; 1] = ["elapsed"];

pub(crate) const CONTAINED: [(&str, &str); 12] = [
    ("eframe", "crates/everything/src/ui"),
    ("egui_extras", "crates/everything/src/ui"),
    ("egui_kittest", "crates/everything/src/ui"),
    ("globset", "crates/everything/src/domain/filter"),
    ("jiff", "crates/everything/src/ui/format"),
    ("notify", "crates/everything/src/system/watch"),
    ("windows_sys", "crates/everything/src/system/win32"),
    ("toml", "crates/everything/src/system/store"),
    ("tray_icon", "crates/everything/src/system/tray"),
    ("proc_macro2", "xtask/src/code"),
    ("quote", "xtask/src/code"),
    ("syn", "xtask/src/code"),
];
