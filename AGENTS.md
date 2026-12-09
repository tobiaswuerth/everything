# everything: agent notes

## Gate

`cargo xtask gate` is the one gate command. It runs, in order: rustfmt, the source checks in `xtask/src/code` (module/function/type limits, duplicates, layer rules, contained libraries), clippy with every lint group as errors, cargo-machete, cargo-deny (bans, licenses, sources), actionlint, zizmor, gitleaks, the test suite plus the GUI smoke under coverage (100% lines and functions), and finally the release build, smoked from a clean folder.

Faster loops: `cargo xtask check` (format, source checks, clippy), `cargo xtask coverage`, `cargo xtask smoke`, or `cargo nextest run -E 'test(name)'`.

Tools the gate needs (CI installs the same versions through `.github/actions/gate-tools`): cargo-nextest 0.9.152, cargo-llvm-cov 0.9.2, cargo-deny 0.22.1, cargo-machete 0.10.1, zizmor 1.33.1, actionlint 1.7.12, gitleaks 8.30.1.

## Decisions

- Supported platform: Windows x64 only, Rust 1.100.0 pinned in `rust-toolchain.toml` (oldest = newest supported toolchain).
- Branch coverage is not measured: it needs a nightly toolchain.
- Duplicate crate versions (owner decision 2026-12-09): clippy's `multiple_crate_versions` is off because it cannot be limited to Windows; cargo-deny fails on any duplicate in the Windows build except the five upstream ones listed in `deny.toml`.
- Live updates (owner decision 2026-12-09): a directory watcher (notify, ReadDirectoryChangesW) for every user instead of the NTFS USN journal, whose reader needs administrator rights and so could never be covered by the gate, which runs without them. CC0-1.0, notify's license, is allowed in `deny.toml` for it.
- Merging (owner decision 2026-12-09): `main` is protected. Changes land through a pull request whose `gate` check passed on a branch that is up to date with `main`; this binds administrators too, and force pushes and deleting `main` are blocked.
- Lints switched off in `Cargo.toml`, `clippy.toml` and `.github/zizmor.yml` each contradict a kept lint or a rule of the owner; the reason is next to each.

## Layers

`crates/everything/src` is layered by folder: `domain` (pure: index, folder tree, sort orders, the snapshot of a main index plus a delta of live changes that is merged into a new main index once it outgrows 1/64 of it, search and sorted rows over a snapshot, the changes a directory watcher reports, exclude rules, settings and column layout models) <- `system` (file system and shell: scanner and relisting, directory watcher, settings and layout stores, data folder, roots, Explorer, system fonts, tray icon) <- `app` (application core: controller, indexer and its background jobs, live-update pacing, results and row selection; no GUI) <- `ui` (egui presentation: window, table, settings dialog, theme, tray docking, display formatting, icon) <- `cli` (entry point: arguments, data folder, launching the window) <- `main.rs`. `xtask` enforces the direction (`crate::` and `super::` paths alike), that `domain` does no I/O, that every module has a file of its own (tests in a sibling `tests.rs`), and that eframe/egui_extras/egui_kittest (ui), globset (domain/filter), jiff (ui/format), notify (system/watch), toml (system/store), tray_icon (system/tray) and syn/quote/proc_macro2 (xtask/src/code) stay in their owning module. Test helpers live in `test_support`: fakes of the ports, temporary files, index fixtures.

## Files the app owns

- Data folder `%APPDATA%\everything-index` (or `everything-index-<suffix>` when that name holds someone else's files): chosen and created by `system/data_dir.rs`, which marks it with `.everything-index` and finds it again by that marker. Never deleted by the app.
- `settings.toml` in the data folder: written only by `system/store.rs` (atomically: temporary file, then rename). Never deleted by the app; the user deletes it to reset settings.
- `layout.toml` in the data folder: column order, visibility and widths, written only by `system/store.rs` (atomically) when they change. Never deleted by the app; deleting it resets the columns.
- `index.bin` in the data folder: the last scan's index (names, sizes, dates, unreadable folders) with a format version and the scan settings it was made for, written only by `system/cache.rs` (atomically) after each completed scan and read at startup. Never deleted by the app; a file of another version or for other settings is ignored and replaced by the next scan.
- `<file>.<process id>.<n>.tmp` beside `settings.toml`, `layout.toml` and `index.bin`: the temporary file of an atomic write, renamed into place by `system/atomic.rs`. One is left behind only when the app is killed mid-write; the next write of that file deletes leftovers of other processes.
- The gate writes only below `target/` (`target/gate`, `target/coverage`), recreated on every run.

## Dependencies

Add or update only to releases published at least a week ago (unless the update fixes an advisory):

```powershell
$env:RUSTC_BOOTSTRAP = '1'; cargo generate-lockfile -Zunstable-options --publish-time <UTC time a week ago>; $env:RUSTC_BOOTSTRAP = ''
```

`pin-project-lite 0.2.19` is younger than that rule allowed when it was locked: every older release is yanked.

## Releases

Bump `version` in the workspace `Cargo.toml` and add its section to `CHANGELOG.md` in a pull request. Once it is merged, push a tag `v<version>` on that commit of `main`. `.github/workflows/release.yml` runs the gate, zips `everything.exe` with README and LICENSE, and attaches the zip and its SHA-256 to a GitHub release.
