# Contributing

Bug reports and feature requests are welcome as [issues](https://github.com/tobiaswuerth/everything/issues/new/choose). For a bug, the forms ask for the version, the Windows version and the steps that show it.

## Changes

1. Install the Microsoft C++ Build Tools; the pinned Rust toolchain (`rust-toolchain.toml`) installs itself. The gate's tools and their versions are listed in [AGENTS.md](AGENTS.md#gate).
2. Write the test first: every behaviour a user sees has a test that drives it through the window (egui_kittest), the command line or the module's public functions.
3. Run `cargo xtask gate`. It must pass: formatting, lints with every clippy group as errors, the layer and size rules in `xtask`, dependency and secret checks, every test, 100% coverage of lines, functions and branches, and the release build.
4. Open a pull request against `main`. It merges once the `gate` check passed on a branch that is up to date with `main`.

`cargo xtask check` (format, source rules, clippy) and `cargo nextest run -E 'test(name)'` are the faster loops while working. [AGENTS.md](AGENTS.md) describes the layers, the files the app owns and the decisions behind the rules.

## Conventions

- Code: layered by folder (`domain`, `system`, `app`, `ui`, `cli`); only `system/win32` holds `unsafe` code, one Windows call per block with its reason.
- Tests: no real clock, network or user data; each test takes its folders from `tempfile`.
- Changes worth noting go into [CHANGELOG.md](CHANGELOG.md) under the next version.
