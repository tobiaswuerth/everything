# everything: agent notes

## Gate

`cargo xtask gate` is the one gate command. It runs, in order: rustfmt, dprint (TOML, YAML and Markdown, configured in `dprint.json` with checksum-pinned plugins), the source checks in `xtask/src/code` (module/function/type limits, duplicates with local names normalised, layer rules and module cycles, contained libraries), clippy with every lint group as errors, cargo-machete, cargo-deny (bans, licenses, sources), actionlint, zizmor, gitleaks over the tracked files (`git ls-files`, copied to `target/gate/secrets`), the test suite on the supported stable toolchain, the test suite plus the GUI smoke under coverage on the nightly pinned as `COVERAGE_TOOLCHAIN` in `xtask/src/config.rs` (installed by the gate through rustup), which must reach 100% of lines, functions and branches (each branch side never taken is listed from cargo-llvm-cov's LCOV report), and finally the release build, which must not import a Visual C++ runtime DLL (the C runtime is linked statically, `.cargo/config.toml`) and must hold the icon group Explorer shows (`crates/everything/build.rs` writes it with `crates/icon` and links it), smoked from a clean folder.

Faster loops: `cargo xtask check` (format, source checks, clippy), `cargo xtask coverage`, `cargo xtask smoke`, or `cargo nextest run -E 'test(name)'`. `cargo xtask properties` runs the tests once with a fresh random proptest seed, which it prints; the release workflow runs it, and `PROPTEST_RNG_SEED=<seed>` reproduces a failure.

Tests run through nextest only: its setup script (`.config/nextest.toml`, the experimental `setup-scripts` feature) points `APPDATA`, `LOCALAPPDATA`, `USERPROFILE` and `HOME` of every test below the file `Cargo.toml`, where nothing can be created, so a test that reaches the user's data folders through the environment fails. Tests take their folders from `tempfile`.

Tools the gate needs (CI installs the same versions through `.github/actions/gate-tools`): cargo-nextest 0.9.152, cargo-llvm-cov 0.9.2, cargo-deny 0.22.1, cargo-machete 0.10.1, zizmor 1.33.1, actionlint 1.7.12, gitleaks 8.30.1, dprint 0.66.1.

## Decisions

- Supported platform: Windows x64 only, Rust 1.100.0 pinned in `rust-toolchain.toml` (oldest = newest supported toolchain).
- Coverage (owner decision 2026-12-10): 100% of lines, functions and branches, without exception. rustc counts branches only behind an unstable option, so coverage runs on a nightly pinned by date (`COVERAGE_TOOLCHAIN`), at least a week old and changed only on purpose; the tests also run on the supported stable toolchain. Code regions are not held to a threshold: every `?` is a region, including exits only an operating-system failure can reach, and a threshold on them rewards hiding such exits rather than testing them.
- Duplicate crate versions (owner decision 2026-12-09): clippy's `multiple_crate_versions` is off because it cannot be limited to Windows; cargo-deny fails on any duplicate in the Windows build except the five upstream ones listed in `deny.toml`.
- Live updates (owner decision 2026-12-09): a directory watcher (notify, ReadDirectoryChangesW) for every user instead of the NTFS USN journal, whose reader needs administrator rights and so could never be covered by the gate, which runs without them. CC0-1.0, notify's license, is allowed in `deny.toml` for it.
- Merging (owner decision 2026-12-09): `main` is protected. Changes land through a pull request whose `gate` check passed on a branch that is up to date with `main`; this binds administrators too, and force pushes and deleting `main` are blocked.
- Unsafe code (owner decision 2026-12-10): only `crates/everything/src/system/win32` may hold `unsafe` code or set the `unsafe_code` lint, which is denied everywhere else; `xtask` fails both outside it, inside macro bodies too. Each unsafe block makes one call and states why it is sound in a `SAFETY:` comment (clippy `multiple_unsafe_ops_per_block` and `undocumented_unsafe_blocks`), and only safe functions leave the module.
- Lints switched off in `Cargo.toml`, `clippy.toml` and `.github/zizmor.yml` each contradict a kept lint or a rule of the owner; the reason is next to each.

## Layers

`crates/everything/src` is layered by folder: `domain` (pure: index, folder tree, sort orders, the snapshot of a main index plus a delta of live changes that is merged into a new main index once it outgrows 1/64 of it, search and sorted rows over a snapshot, the changes a directory watcher reports, exclude rules, settings and window layout models, the footprint of listed rows over their folders and the size map's tile layout (`footprint`, `treemap`)) <- `system` (file system and shell: scanner and relisting, directory watcher, settings and layout stores, index file (`cache`), atomic file writes (`atomic`), data folder, roots, Explorer, system fonts, tray icon, the callback that wakes the window from background threads (`wake`), one app per data folder (`instance`), and the Windows API behind safe functions (`win32`: directory listings, long names, fixed drives, console output, named events)) <- `app` (application core: controller, indexer and its background jobs, live-update pacing, results and row selection, measuring the size map in the background (`measure`); no GUI) <- `ui` (egui presentation: window and its start (`start`), table, scroll bar labels, size map, settings dialog, theme, tray docking, display formatting) <- `cli` (entry point: arguments, data folder, launching the window) <- `main.rs`. `xtask` enforces the direction (`crate::` and `super::` paths alike, inside macro bodies too), that the modules of a layer form no cycle (tests excluded), that `domain` does no I/O (`std::env`, `fs`, `io`, `net`, `os`, `process`, `thread`, and no clock reads), that every module has a file of its own (tests in a sibling `tests.rs`), and that eframe/egui_extras/egui_kittest (ui), globset (domain/filter), jiff (ui/format), notify (system/watch), toml (system/store), tray_icon (system/tray), windows_sys (system/win32) and syn/quote/proc_macro2 (xtask/src/code) stay in their owning module. Test helpers live in `test_support`: fakes of the ports, temporary files, index fixtures.

`crates/icon` (package `everything-icon`) holds the icon's 32 by 32 drawing, which the window and the tray show, and the writer of the Windows resources that carry it in `everything.exe`. It is a crate of its own because the app's build script needs it too, and a build script cannot use the crate it builds.

## Files the app owns

- Data folder `%APPDATA%\everything-index` (or `everything-index-<suffix>` when that name holds someone else's files): chosen and created by `system/data_dir.rs`, which marks it with `.everything-index` and finds it again by that marker; a data folder deleted while the app runs is made again, with its marker, by the next save. Never deleted by the app.
- `settings.toml` in the data folder: written only by `system/store.rs` (atomically: temporary file, then rename). Never deleted by the app; the user deletes it to reset settings.
- `settings.lock` in the data folder: created by `system/store.rs` and locked while settings are compared and written, so two instances cannot both save; Windows lifts the lock when the save ends, even when the app is killed. Never deleted by the app, as a file deleted on close stays in the way while another program, such as a virus scanner, has it open; deleting it by hand is harmless.
- `layout.toml` in the data folder: column order, visibility and widths, and the size map's panel (shown, width, levels, boxes, measure), written only by `system/store.rs` (atomically) when they change. Never deleted by the app; deleting it resets the columns and the map.
- `index.bin` in the data folder: the last scan's index (names, sizes, dates, unreadable folders) with a format version and the scan settings it was made for, written only by `system/cache.rs` (atomically) after each completed scan and read at startup. Never deleted by the app; a file of another version or for other settings is ignored and replaced by the next scan.
- `<file>.<process id>.<n>.tmp` beside `settings.toml`, `layout.toml` and `index.bin`: the temporary file of an atomic write, renamed into place by `system/atomic.rs`. One is left behind only when the app is killed mid-write; the next write of that file deletes leftovers last modified more than an hour ago, so the running writes of another instance sharing the folder are left alone.
- The gate writes below `target/` (`target/gate`, `target/coverage`), recreated on every run. Tests also create folders in `%TEMP%` through `tempfile`, some with a deny entry in their ACL; each test deletes its folders and removes the entry when it ends, so only a killed test run leaves them behind.

## Dependencies

Add or update only to releases published at least a week ago (unless the update fixes an advisory):

```powershell
$env:RUSTC_BOOTSTRAP = '1'; cargo generate-lockfile -Zunstable-options --publish-time <UTC time a week ago>; $env:RUSTC_BOOTSTRAP = ''
```

`pin-project-lite 0.2.19` is younger than that rule allowed when it was locked: every older release is yanked.

## Releases

Bump `version` in the workspace `Cargo.toml`, and the version of `everything-icon` under `[workspace.dependencies]` with it (cargo fails to resolve a mismatch), and add its section to `CHANGELOG.md` in a pull request. Once it is merged, push a tag `v<version>` on that commit of `main`. `.github/workflows/release.yml` checks the locked dependencies for advisories, runs the gate and the property tests with a fresh seed, zips `everything.exe` with README and LICENSE, unzips it into a clean folder and runs `everything.exe --version` there, all with read-only rights; a second job with write rights only attaches the zip and its SHA-256 to a GitHub release. Run the workflow by hand (workflow_dispatch) to try the packaging before tagging; it publishes only for a tag. `.github/workflows/audit.yml` checks the locked, the newest and the lowest allowed dependency versions for advisories every week and on demand.
