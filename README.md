# everything

[![ci](https://github.com/tobiaswuerth/everything/actions/workflows/ci.yml/badge.svg)](https://github.com/tobiaswuerth/everything/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/tobiaswuerth/everything)](https://github.com/tobiaswuerth/everything/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![platform: Windows x64](https://img.shields.io/badge/platform-Windows%20x64-0078d4)

Instant file name search for Windows that needs no administrator rights. It indexes the folders you choose with a parallel scan, keeps the index current with a directory watcher, and finds names as you type across millions of files.

![The window: a sorted file list, the scroll map beside its scroll bar, and the size map](docs/screenshot.png)

## Features

- **Search as you type.** Case-insensitive substring match on names. All space-separated terms must match (`report 2024`); quotes keep a term's spaces (`"my docs"`); a term with `\` or `/` matches the full path (`docs\rep`).
- **Fast at any size.** Every sort order is built with the index, so results come back sorted. The last index is listed at once on start while a fresh scan runs in the background.
- **Live.** Changes below the indexed folders are merged within a second or two, without a rescan. Where a folder cannot be watched, a timed rescan steps in.
- **Columns.** Name, Path, Size and Date Modified, plus Date Created, Type and Status on request. Click a header to sort; right-click it to show, hide, reorder, lock or fit the columns to the window; double-click a border to fit a column to its content.
- **Scroll map.** Beside the scroll bar, marks show where each first letter, folder, size step, year, month, day or type of the sorted column begins. Hover to magnify, click to jump, drag the edge to resize.
- **Size map.** Tiles show where the listed entries take up space, by bytes or by count. Click a tile to select its entry; right-click for Show inside or Filter, which lists only what lies in its folder.
- **Row actions.** Open, Show in Explorer, copy names or paths (in quotes where they hold a space), Filter to the row's folder. Delete moves the selection to the Recycle Bin and Shift+Delete deletes it for good, each after a question.
- **Excludes.** Skip folders and files by name glob (`node_modules`, `*.tmp`) or path glob (`**\.git`); excluded folders are never scanned.
- **Portable.** One `everything.exe`: no installer, service or runtime. Light and dark theme; it keeps running in the tray when closed.

## Install

Requires Windows 10 or 11 (x64). Download `everything-vX.Y.Z-windows-x64.zip` from [Releases](https://github.com/tobiaswuerth/everything/releases), check it against its `.sha256` file, unzip, and run `everything.exe`. Started again, it asks first and by default brings the running window forward.

| Option                | Effect                                                              |
| --------------------- | ------------------------------------------------------------------- |
| `--minimized`         | Start minimized, for example from autostart                         |
| `--hidden`            | Start off-screen without taskbar button or tray icon; closing quits |
| `--help`, `--version` | Print usage or version and exit                                     |

## Settings

| Setting                  | Meaning                                                            | Default                                |
| ------------------------ | ------------------------------------------------------------------ | -------------------------------------- |
| Folders to index         | Full paths of the folders to scan                                  | all fixed drives                       |
| Excluded names           | Globs matched against each file and folder name                    | `.venv`, `__pycache__`, `node_modules` |
| Excluded paths           | Globs matched against full paths                                   | none                                   |
| Rescan every N minutes   | Where live updates are unavailable, scan again after N (1 to 1440) | on, 10                                 |
| Theme                    | Light or Dark                                                      | Light                                  |
| Keep running in the tray | Closing the window hides it to the tray                            | on                                     |
| Scroll map               | Marks the sorted column's values beside the scroll bar             | on                                     |

Everything lives in `%APPDATA%\everything-index`:

- `settings.toml`: the settings, editable by hand. A file that does not load is reported and never overwritten; delete it to reset.
- `layout.toml`: columns, sort order, window placement and both maps; delete it to reset them.
- `index.bin`: the last scan's index; delete it to start without one.

"All fixed drives" leaves out network, removable, optical and `subst` drives. Junctions and symbolic links are listed but not followed, and folders that cannot be read show in red and are counted in the status bar, where a click on the count sorts them first.

## Build from source

Requires the Microsoft C++ Build Tools; the Rust toolchain in `rust-toolchain.toml` installs itself.

```powershell
cargo build --release --locked -p everything
```

The binary is `target\release\everything.exe`, with the C runtime linked statically. `cargo xtask gate` runs every check ([AGENTS.md](AGENTS.md)); changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License

MIT. The bundled egui fonts are under the OFL-1.1 and Ubuntu Font License.
