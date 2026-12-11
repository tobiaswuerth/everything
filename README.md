# everything

[![ci](https://github.com/tobiaswuerth/everything/actions/workflows/ci.yml/badge.svg)](https://github.com/tobiaswuerth/everything/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/tobiaswuerth/everything)](https://github.com/tobiaswuerth/everything/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![platform: Windows x64](https://img.shields.io/badge/platform-Windows%20x64-0078d4)

Instant file name search for Windows that needs no administrator rights. It indexes the folders you choose with a fast parallel scan and finds names as you type, across millions of files. It works on machines where MFT-based search tools need elevation or a service.

![The everything window listing files and folders with their path, size and modification date, and beside the list the size map, which shows how much space each folder takes up as nested tiles](docs/screenshot.png)

## Features

- **Search as you type**: case-insensitive substring match on names. Space-separated terms must all match (`report 2024`). A term containing `\` or `/` matches against the full path (`docs\rep`).
- **Sortable columns**: Name, Path, Size and Date Modified, and on request Date Created and Type (the extension, Folder, or File for a name without one). Click a header to sort, click again to reverse. Every sort order is precomputed once, so results come back already sorted. Right-click a header to show, hide or reorder columns, to fit them to the list's width once (Fit columns now), or to keep them fitted whenever the window or the size map changes it (Fit columns to window); drag a column edge to resize it. Column layout and widths are kept between sessions.
- **Scroll map**: the list's scroll bar sits in a strip of its own right of the list, left of the size map, wide, high in contrast and with a handle long enough to grab in millions of rows. Beside it the scroll map marks where the values of the sorted column begin, each with a tick: first letters, the top folders and those within them, round sizes in steps of 1, 2 and 5, years, months and days (No date where none is known), or types. Coarse marks always show and finer ones where there is room; hovering the strip stretches the map around the pointer like a fisheye lens, so finer marks show there. A band shows the rows in view, and a click on a mark scrolls the list to where it begins. Settings can turn the map off.
- **Size map**: the Size map button opens a panel beside the list that shows where the listed entries take up space, as nested tiles, one per folder or file, sized by bytes or, with Count, by entries. Tiles sets how many it draws (10 to 2,000): the indexed folders come first, and each further tile shows the largest folder inside, whatever its depth, so the tiles end up of similar size; entries far smaller than that merge into one Other tile per folder. Up to eight regions of similar area take a colour of their own, and tiles within a region differ in shade. The tile under the pointer is outlined; click it to select and scroll to its entry in the list, or right-click it for Show inside, which shows a folder's contents on tiles of their own, and Show in list. Reload shows the map as at first again. It follows the search and is measured in the background, so the window never waits, even for millions of entries: a new search shows a spinner until its map is ready, and live changes update the map at most every three seconds without clearing it. Drag the panel's edge to resize it. The panel, its width and its choices are kept between sessions.
- **Row actions**: click, Ctrl+click and Shift+click select rows. Right-click a row to open it, show it in Explorer, or copy the names or full paths of the selected rows; double-click opens it.
- **Delete**: once a row was clicked, Delete asks before it moves the selected files and folders to the Recycle Bin, and Shift+Delete before it deletes them for good; a selected folder takes what it holds along. Windows asks before it deletes for good what the Recycle Bin cannot take. Paths that Windows would read as another entry, such as names that end in a dot or a space, or paths below a folder to index written with `/`, `.` or `..`, are left alone and reported. The rows go once live updates report the deletion (where folders cannot be watched, with the next scan), and the status bar names what could not be deleted. Typing goes on with the search.
- **Instant start**: the index of the last scan is saved and listed right away on the next start, while a fresh scan updates it in the background. Changing the folders or exclusions starts a new scan.
- **Live updates**: a directory watcher (no administrator rights needed) reports changes below the indexed folders. The changed folders are listed again and merged into the index a second or two later, without a full scan, and selected rows stay selected. If the watcher loses changes because too many arrive at once, a full rescan runs; folders that cannot be watched are reported in the status bar.
- **Live and Rescan**: while live updates follow every indexed folder, the top bar shows **Live** with a green dot, which rings for a moment when a change arrives, and **Indexing…** while a scan runs; click or right-click Live for **Rescan now**. Where live updates are unavailable, the top bar shows the Rescan button instead, which scans again at any time, and a new scan also starts 10 minutes after the last one finished; Settings turn this off or change the minutes. While live updates follow every indexed folder, Settings show this option as not needed and it cannot be changed.
- **Exclude rules**: skip folders and files by name glob (`.venv`, `node_modules`, `*.tmp`) or by path glob (`C:\Windows`, `**\.git`). Excluded folders are never scanned. Each list holds at most 10'000 patterns of up to 1'000 characters, 100'000 characters in all. A rule also matches its exact text, so `D:\Photos\[old]` excludes that folder although `[` and `{` are glob syntax.
- **User rights only**: reads directory listings with standard Windows APIs; unreadable folders are counted in the status bar (hover to see which). Junctions and symbolic links are listed but not followed. Folder dates are exact: each folder's date comes from its own listing, not from the copy in its parent's listing, which Windows refreshes only once the folder is opened again. Names ending in a dot or a space are indexed as they are.
- **Tray**: closing the window keeps everything running in the notification area, so the index stays current; click the tray icon or choose Show to bring the window back, and Exit to quit. Settings turn this off.
- **One app**: starting everything again while it runs asks whether to start a second app; No, the default, brings the running window forward, from the tray too. A start with `--minimized` or `--hidden` leaves the running app as it is without asking. A start without administrator rights cannot reach an everything that runs as administrator, so it only asks whether to start a second app.
- **Light and dark theme**, chosen in Settings. Text uses Segoe UI with the Windows fonts for Chinese, Japanese, Korean and Indic scripts as fallbacks, so names in those scripts are readable.
- **Portable**: one `everything.exe`, no installer, no Visual C++ redistributable, no service; in the background only while its tray icon is shown.

## Install

Requires Windows 10 or 11 (x64). Download `everything-vX.Y.Z-windows-x64.zip` from [Releases](https://github.com/tobiaswuerth/everything/releases), check it against the `.sha256` file next to it, unzip, and run `everything.exe`.

| Option                | Effect                                                                                         |
| --------------------- | ---------------------------------------------------------------------------------------------- |
| `--minimized`         | Start minimized, for example from autostart                                                    |
| `--hidden`            | Start off-screen without a taskbar button or tray icon, for automated checks; closing it quits |
| `--help`, `--version` | Print usage or version and exit                                                                |

## Settings

Click **Settings** to edit, one entry per line:

| Setting                  | Meaning                                                                                                              | Default                                |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| Folders to index         | Full paths of the roots to scan, such as `D:\Data`; repeated or nested folders are scanned once                      | all fixed drives                       |
| Excluded names           | Globs matched against each file and folder name                                                                      | `.venv`, `__pycache__`, `node_modules` |
| Excluded paths           | Globs matched against full paths                                                                                     | none                                   |
| Rescan every N minutes   | Where live updates are unavailable, scan again N minutes (1 to 1440) after the last scan finished; can be turned off | on, 10 minutes                         |
| Theme                    | Light or Dark                                                                                                        | Light                                  |
| Keep running in the tray | Closing the window hides it to the tray instead of quitting                                                          | on                                     |
| Scroll map               | Marks the sorted column's values beside the list's scroll bar                                                        | on                                     |

Settings are stored in `%APPDATA%\everything-index\settings.toml`. If a folder of that name already belongs to something else, a folder named `everything-index-<random suffix>` is used instead. The marker file `.everything-index` identifies the folder as ours. Delete `settings.toml` to reset the settings. The same folder holds `layout.toml` (column order and widths, the sort order, the window's size and place and whether it was maximized, and the size map's panel; the window opens as it was left, and one left on a monitor no longer there comes back on screen) and `index.bin`, the saved index with the names, sizes and dates of every indexed file; delete `index.bin` to start without it. An index saved by 0.5.0 or earlier has no creation dates: Date Created stays empty until the next scan.

You can also edit `settings.toml` by hand; it holds the keys `roots`, `exclude_names`, `exclude_paths`, `rescan`, `rescan_minutes`, `close_to_tray` and `theme`. A file that does not load, for example because of a typo in a key name, is reported in the status bar and is never overwritten, and nothing is indexed until it loads: fix or delete it, then click Rescan. If the file changed while everything was running, Save writes nothing, switches to the file's contents and shows them in the dialog. Saving from the dialog rewrites the file without comments.

"All fixed drives" leaves out network, removable and optical drives and drives made with `subst`, which may be slow, gone or a copy of another drive.

Started from a console, `--help`, `--version` and errors print there; started from Explorer, an error at start is shown in a message box.

## Build from source

Requires Rust (the toolchain in `rust-toolchain.toml` installs automatically) and the Microsoft C++ Build Tools (the Visual Studio Build Tools workload "Desktop development with C++", for the MSVC linker and the Windows SDK). The C runtime is linked statically, so the built `everything.exe` needs no Visual C++ redistributable.

```powershell
cargo build --release --locked -p everything
```

The binary is `target\release\everything.exe`. Development checks run with `cargo xtask gate`; see [AGENTS.md](AGENTS.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License

MIT. The bundled egui fonts are under the OFL-1.1 and Ubuntu Font License.
