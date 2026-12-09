# everything

Instant file name search for Windows that needs no administrator rights. It indexes the folders you choose with a fast parallel scan and finds names as you type, across millions of files. It works on machines where MFT-based tools need elevation or a service.

## Features

- **Search as you type**: case-insensitive substring match on names. Space-separated terms must all match (`report 2024`). A term containing `\` or `/` matches against the full path (`docs\rep`).
- **Sortable columns**: Name, Path, Size, Date Modified. Click a header to sort, click again to reverse. Every sort order is precomputed once, so results come back already sorted.
- **Exclude rules**: skip folders and files by name glob (`.venv`, `node_modules`, `*.tmp`) or by path glob (`C:\Windows`, `**\.git`). Excluded folders are never scanned.
- **User rights only**: reads directory listings with standard Windows APIs; unreadable folders are counted in the status bar (hover to see which).
- **Light and dark theme**, chosen in Settings.
- **Portable**: one `everything.exe`, no installer, no service, no background process. `everything.exe --minimized` starts it minimized, for example from autostart; `--hidden` starts it off-screen without a taskbar button, for automated checks.

## Install

Download `everything-vX.Y.Z-windows-x64.zip` from [Releases](https://github.com/tobiaswuerth/everything/releases), check it against the `.sha256` file next to it, unzip, and run `everything.exe`.

## Settings

Click **Settings** to edit, one entry per line:

| Setting | Meaning | Default |
| --- | --- | --- |
| Folders to index | Roots to scan; repeated or nested folders are scanned once | all drives `C:` to `Z:` |
| Excluded names | Globs matched against each file and folder name | `.venv`, `__pycache__`, `node_modules` |
| Excluded paths | Globs matched against full paths | none |
| Theme | Light or Dark | Light |

Settings are stored in `%APPDATA%\everything-index\settings.toml`. If a folder of that name already belongs to something else, a folder named `everything-index-<random suffix>` is used instead. The marker file `.everything-index` identifies the folder as ours. Delete `settings.toml` to reset the settings.

You can also edit `settings.toml` by hand; it holds the keys `roots`, `exclude_names`, `exclude_paths` and `theme`. A file that does not load, for example because of a typo in a key name, is reported in the status bar and is never overwritten: fix or delete it before saving from the dialog. Saving from the dialog rewrites the file without comments.

## Build from source

Requires Rust (the toolchain in `rust-toolchain.toml` installs automatically).

```powershell
cargo build --release --locked -p everything
```

The binary is `target\release\everything.exe`. Development checks run with `cargo xtask gate`; see [AGENTS.md](AGENTS.md).

## License

MIT. The bundled egui fonts are under the OFL-1.1 and Ubuntu Font License.
