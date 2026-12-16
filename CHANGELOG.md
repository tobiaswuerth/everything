# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [1.0.1] - 2026-12-16

### Changed

- The README opens with a header image, a title and a one-line intro, and its screenshot shows the window as the window draws it.

### Fixed

- Holding the scroll bar's handle still no longer makes a list of millions of rows jump back and forth by a row ([#63](https://github.com/tobiaswuerth/everything/issues/63)).
- Locked columns keep their width while the list narrows, also while the size map's edge is dragged: the unlocked columns give way first, and the locked ones only once the others are at their least, then all alike. Dragging a panel's edge far and back leaves the columns as wide as they were ([#74](https://github.com/tobiaswuerth/everything/issues/74)).
- A double-click on a column's border fits the column to every row of the list, not only the rows in view, and no wider than its widest text ([#75](https://github.com/tobiaswuerth/everything/issues/75)).
- Where the columns already fill the list, a double-click on a border makes room for the column by narrowing the other unlocked columns ([#76](https://github.com/tobiaswuerth/everything/issues/76)).

## [1.0.0] - 2026-12-12

The first stable release. From here on, the command-line options, the files in the data folder (`settings.toml`, `layout.toml`, `index.bin`) and the sign-in entry change only as [Semantic Versioning](https://semver.org/) allows: within 1.x by addition, and every file an older version wrote is read and upgraded without a manual step.

### Added

- Start at sign-in, in the background, a box in Settings, makes Windows start the app in the tray when you sign in, or minimized where it does not keep running in the tray. Windows keeps the choice, as the value `everything-index` in the current user's list of startup programs, so Task Manager's Startup apps shows it and can switch it off; Settings then shows it off, and ticking it switches it on again. Where Windows starts another copy of the app, Settings names it, and ticking the box moves the entry to the copy in use ([#72](https://github.com/tobiaswuerth/everything/issues/72)).
- `--background` starts the app the way the sign-in entry does.
- CONTRIBUTING.md, SECURITY.md and issue forms for bug reports and feature requests.

### Changed

- The README covers the sign-in start, uninstalling and the app's limits.

### Fixed

- A column dragged wider stops at the end of the list while it is dragged, not only once it is let go.
- A layout that could not be saved, as while another program held `layout.toml`, is saved with the next change or at exit instead of being lost.
- The notes of 0.3.0 said that Windows takes final and medial sigma, or long s and s, for one letter. It keeps them apart in file names; the search still matches them, as it matches letters that differ in case.
- Two folders to index whose names differ in more than case, such as one named with the Kelvin sign and one with K, are both scanned. Folders were told apart by their lower case, which merges such names, instead of the way Windows compares them.

## [0.7.0] - 2026-12-12

### Added

- Filter, in a row's menu and in a size-map tile's menu, lists only what lies in that folder, or for a file in the folder it lies in ([#66](https://github.com/tobiaswuerth/everything/issues/66)).
- The search takes a term in double quotes as one, spaces and all (`"my docs"`); a quote left open runs to the end ([#66](https://github.com/tobiaswuerth/everything/issues/66)).
- Folders that cannot be read show their name in the error colour, with a tip that what they hold is not indexed. A Status column, hidden until ticked, says Unreadable, and a click on the status bar's count of such folders shows it and sorts them first; hovering the count still names them ([#69](https://github.com/tobiaswuerth/everything/issues/69)).
- Lock width, in a header's menu, keeps a column as wide as it is when the columns are fitted, so the unlocked ones share the room. Size, the dates and Status are locked by default, and Size and the dates start as wide as their values; `layout.toml` keeps a lock as `locked` ([#59](https://github.com/tobiaswuerth/everything/issues/59)).
- A double-click on a column's border fits the column to its content ([#57](https://github.com/tobiaswuerth/everything/issues/57)).
- Hovering a tile of the size map also outlines the tiles that hold it, up to the top ([#68](https://github.com/tobiaswuerth/everything/issues/68)).

### Changed

- Live shows its green dot alone; the ring that blinked around it on each change is gone ([#56](https://github.com/tobiaswuerth/everything/issues/56)).
- The size map's Size and Count buttons keep an outline while off ([#65](https://github.com/tobiaswuerth/everything/issues/65)).
- The largest tiles of the size map take a colour each, on whichever drive they lie, and the rest share the default ([#60](https://github.com/tobiaswuerth/everything/issues/60)).
- Copy full path puts a path that holds a space in double quotes ([#62](https://github.com/tobiaswuerth/everything/issues/62)).
- Sorted by a date, entries without one come last in either direction ([#64](https://github.com/tobiaswuerth/everything/issues/64)).
- The README's screenshot shows the window at rest ([#61](https://github.com/tobiaswuerth/everything/issues/61)).

### Fixed

- A selection survives a full scan: the entries at the same paths stay selected ([#67](https://github.com/tobiaswuerth/everything/issues/67)).
- No column reaches behind the scroll map: a dragged column stops at the strip, and in a window too narrow for the columns the last ones give way, narrower first and then out of view, coming back as chosen once there is room ([#58](https://github.com/tobiaswuerth/everything/issues/58)).
- A hidden start adds no tray icon, as documented, so the gate's runs no longer leave entries in Windows' list of tray icons ([#70](https://github.com/tobiaswuerth/everything/issues/70)).

## [0.6.1] - 2026-12-11

### Changed

- The scroll bar's handle is a slim grey bar in its track instead of a black block, and darkens while hovered or held.
- The scroll map's ticks start at its left edge, and its labels follow them in one left-aligned column; the scroll bar stays at the strip's right edge.
- Dragging the edge between the list and the scroll map sets the map's width, from 60 to 400 points; `layout.toml` keeps it under `[list]`, where whether the columns fit the list now sits too.
- The size map's controls wrap onto a second line when the map is narrow.
- The README is a third as long.

### Fixed

- A `layout.toml` written by 0.6.0 loads with its column fit, instead of being reported as not valid.
- In a narrow window the list keeps at least 160 points: the strip cannot be dragged over it, and the size map waits until there is room instead of covering the scroll bar.

## [0.6.0] - 2026-12-11

### Added

- Date Created and Type columns, hidden until ticked in a header's menu; sorted by type, folders come first, then files without an extension, then by extension ([#41](https://github.com/tobiaswuerth/everything/issues/41)).
- The header menu fits the shown columns to the list's width once (Fit columns now) or keeps them fitted as the window, the size map or a dragged column changes the room (Fit columns to window) ([#41](https://github.com/tobiaswuerth/everything/issues/41)).
- The window opens where and as large as it was left, maximized if it was, and the list keeps its sort order between sessions; a window left on a monitor that is gone comes back on screen ([#42](https://github.com/tobiaswuerth/everything/issues/42)).
- With live updates on, the top bar says Live, with a dot that rings for a moment on each change, and offers Rescan now on a click; Indexing… shows while a scan runs ([#44](https://github.com/tobiaswuerth/everything/issues/44)).
- The size map's tiles have a menu: Show inside shows a folder's contents on tiles of their own, Show in list selects the entry; Reload shows the map as at first, and the tile under the pointer is outlined ([#45](https://github.com/tobiaswuerth/everything/issues/45)).
- A scroll map beside the list's scroll bar always marks where the values of the sorted column begin: first letters, the top folders and those within them, round sizes in steps of 1, 2 and 5, years, months and days (No date where none is known), or types. Hovering stretches it around the pointer like a fisheye lens, a band shows the rows in view, a click on a mark scrolls there, and Settings can turn it off ([#40](https://github.com/tobiaswuerth/everything/issues/40)).

### Changed

- The list's scroll bar sits in a strip of its own between the list and the size map, so wide columns or the map no longer hide it, and its handle stands out in both themes ([#40](https://github.com/tobiaswuerth/everything/issues/40)).
- The size map's detail is set by its number of tiles alone: each further tile shows the largest folder inside, whatever its depth, so tiles come out of similar size; Levels and the + and − buttons are gone. Up to eight regions of similar area take a colour of their own. Layout files of 0.5.0 load with their boxes as tiles ([#45](https://github.com/tobiaswuerth/everything/issues/45)).
- The Size map button keeps its outline while the map is closed ([#43](https://github.com/tobiaswuerth/everything/issues/43)).
- The window is drawn through Direct3D 12, or Windows' own software renderer where no graphics card serves it.
- The Path column starts 50 points narrower, so the default columns fit beside the strip.
- The index file keeps each entry's creation time (format version 2); an index of 0.5.0 still loads, with Date Created empty until the next scan.

### Fixed

- A click on a file's tile in the size map selects the file, not the folder that holds it ([#45](https://github.com/tobiaswuerth/everything/issues/45)).
- The size map no longer says Measuring… and redraws every 50 ms for as long as files change: live changes update it at most every three seconds without clearing it ([#45](https://github.com/tobiaswuerth/everything/issues/45)).
- A folder to index written with forward slashes or `..` is scanned as Windows spells it ([#36](https://github.com/tobiaswuerth/everything/issues/36)).

## [0.5.0] - 2026-12-11

### Added

- `everything.exe` carries the window's icon, so Explorer shows it too ([#19](https://github.com/tobiaswuerth/everything/issues/19)).
- While the list's scroll bar is hovered or dragged, labels beside it show where each first letter, year, size unit or top folder begins, following the sorted column ([#14](https://github.com/tobiaswuerth/everything/issues/14)).
- A size map beside the list shows where the listed entries take up space, as nested boxes sized by bytes or by entries; it follows the search, is measured in the background, and a click on a box scrolls the list to its first entry ([#17](https://github.com/tobiaswuerth/everything/issues/17)).
- Delete moves the selected rows to the Recycle Bin and Shift+Delete deletes them for good, each after a question in the window; typing after a click on a row goes on with the search ([#16](https://github.com/tobiaswuerth/everything/issues/16)).

### Changed

- While live updates follow every indexed folder, Settings show the Rescan option as not needed, and it cannot be changed: rescans run only where live updates are unavailable ([#18](https://github.com/tobiaswuerth/everything/issues/18)).
- Starting everything while it already runs for the data folder asks whether to start a second app; No, the default, brings the running window forward as before ([#24](https://github.com/tobiaswuerth/everything/issues/24)).
- The list's scroll bar sits at the window's edge instead of after the last column, is wider and always shown, and its handle stays long enough to grab in millions of rows ([#14](https://github.com/tobiaswuerth/everything/issues/14)).

### Fixed

- A start without administrator rights no longer fails with "Access is denied" while everything runs as administrator; it asks whether to start a second app.
- The title bar starts in the theme set in Settings instead of turning from the system's theme to it after the window appears, and what a frame does not cover, such as while the window is resized, shows the theme's background instead of black ([#15](https://github.com/tobiaswuerth/everything/issues/15)).

## [0.4.0] - 2026-12-10

### Changed

- A `settings.toml` that does not load stops indexing instead of falling back to the default settings, which index every drive; fix or delete it, then click Rescan.
- Without configured folders, only fixed drives are indexed: network, removable and optical drives and drives made with `subst` are left out, so a disconnected network drive no longer stalls the start.
- Starting everything again brings the running window forward, from the tray too, instead of starting a second app.

### Fixed

- An exclude rule also matches its exact text, so folders named with `[` or `{`, such as `[old]` or `{GUID}` folders, can be excluded by their path or name.
- Folder dates are exact. They came from the copy in the parent folder's listing, which Windows refreshes only once the folder is opened again, so a folder whose files had just been added, renamed or deleted could show an old date.
- Files and folders whose names end in a dot or a space are indexed and updated live; they were skipped as unreadable or mistaken for a sibling.
- `--help` and `--version` print in the console they were started from, not only through a pipe, and an error at start shows a message box when started from Explorer instead of ending silently.
- A file with two hard links in one folder, reported by its 8.3 short name, is updated under the right name.
- A live update lists a junction or symbolic link that replaced a folder as a scan lists it, instead of indexing the contents of its target ([#21](https://github.com/tobiaswuerth/everything/issues/21)).
- A settings save shortly after another no longer fails with "Access is denied" when another program, such as a virus scanner, has `settings.lock` open; the file now stays in the data folder ([#22](https://github.com/tobiaswuerth/everything/issues/22)).
- A folder that disappears during a scan or a live update, or turns into a file, is no longer reported as unreadable ([#23](https://github.com/tobiaswuerth/everything/issues/23)).

## [0.3.0] - 2026-12-10

### Changed

- The release `everything.exe` links the C runtime statically, so it starts on a Windows without the Visual C++ redistributable.
- Exclude lists hold at most 10'000 patterns of up to 1'000 characters, 100'000 characters in all, so saving a huge list can no longer freeze the window; a list too complex to search together is refused in a few words instead of a message that repeats every pattern.
- The index uses up to half as much memory after a scan or after live changes are merged into it, and typing with live changes, sorting by path and path searches over new folders do much less work.

### Fixed

- Live updates, relists and rescans keep running while the window is minimized or hidden in the tray.
- A live update is paced by its own duration: a Rescan clicked during one, or a menu left open when it ends, no longer pauses live updates for minutes.
- The status bar shows every current problem until whatever reported it knows it is over: a successful rescan clears "the scan stopped unexpectedly", every folder that cannot be watched is listed, and saving the theme or an Explorer failure no longer hides other problems.
- A click acts on the row under the pointer even when a live update changes the list at that moment; a double-click whose rows changed between its clicks selects instead of opening.
- Hiding the window to the tray or minimizing it closes an open menu, which kept the list from updating.
- A burst of file changes wakes the window once instead of once per change.
- A folder that becomes readable again or is deleted is no longer counted as not readable after its next live update, and a changed folder whose details cannot be read is reported instead of silently keeping its old contents.
- A live update that cannot start is followed by a full rescan, retried until it starts; more than 100'000 folders waiting for a live update are replaced by one full rescan.
- Clicking Settings while the dialog is open keeps its unsaved edits.
- Names whose letters Windows treats as equal, such as final and medial sigma (ς, σ) or long s (ſ, s), match each other in searches and sort together.
- Two instances sharing a data folder no longer delete each other's half-written files; only temporary files untouched for an hour are cleaned up.
- Two instances saving their settings at the same moment no longer both succeed with one save lost: the second is told the file changed or is being saved.
- A data folder deleted while everything runs is made again with its marker on the next save, so the next start finds it.
- Without a usable `WINDIR`, Explorer actions and fonts report what to set instead of starting an `explorer.exe` from the program's folder or loading no fonts.
- An `index.bin` with impossible names or entries inside a file is treated as damaged and replaced by the next scan; a `settings.toml` that is not UTF-8 is reported as invalid, with the hint to save it as UTF-8.
- Live updates no longer miss changes inside a watched folder that is itself reached through an 8.3 short name.

## [0.2.1] - 2026-12-09

### Fixed

- Live updates follow folders that Windows reports by their 8.3 short name, such as `PROGRA~1`, instead of missing the change.
- Many changes inside one very large folder, as during a Windows update, no longer make each live update read that folder's entries once per changed path.

## [0.2.0] - 2026-12-09

### Added

- A tray icon: closing the window keeps everything running in the notification area (on by default, a setting). Clicking the icon or choosing Show brings the window back, Exit quits. The window and the tray share a new magnifier icon.
- Live updates: a directory watcher lists files and folders created, changed, renamed or deleted below the indexed folders a second or two later, without a full scan, and selected rows stay selected. A watcher that loses changes triggers a full rescan; folders that cannot be watched are reported in the status bar.
- A Rescan button next to Settings, and periodic rescans where live updates are unavailable: by default a new scan starts 10 minutes after the last one finished. Settings turn this off or set the minutes (1 to 1440); `settings.toml` gains the keys `rescan` and `rescan_minutes`, and older files load with these defaults.
- The index of the last scan is saved in `index.bin` and listed right away on the next start while a fresh scan updates it in the background; the status bar shows the update's progress.
- Selectable rows (click, Ctrl+click, Shift+click) with a context menu to open an item, show it in Explorer, or copy the names or full paths of the selection. Double-click opens an item.
- Right-click a column header to show, hide, reorder or reset columns. Column order, visibility and widths are kept in `layout.toml`.

### Changed

- Sorting by path and preparing the sort orders after a scan are several times faster on large indexes: the path order of 8 million entries takes 0.6 s instead of 4.1 s.
- Searching, sorting, range selection and live updates stay below 0.25 s on an index of 20 million entries and below 0.5 s on 50 million. Searches for paths (terms with `\`) check each folder once instead of every name's full path, and the selection takes a bit per entry.
- New light and dark palettes with a readable Settings dialog: fields grouped under Indexing and Appearance, labelled, with hints, and a highlighted Save button. List text is no longer selectable, so clicks select rows.
- Text uses Segoe UI, with the Windows fonts for Chinese, Japanese, Korean and Indic scripts as fallbacks; such names were drawn as boxes before.
- Column headers are plain clickable labels with a sort arrow instead of buttons.
- Columns keep their width: long names are cut off with an ellipsis (full text on hover) instead of widening the column while scrolling.
- Sizes are right-aligned.
- Sizes are shown in B, KB, MB, GB, TB, PB or EB with three significant digits instead of always in KB.
- Counts group thousands with an apostrophe, such as 7'170'316 objects.

### Fixed

- Typing a search while a scan runs no longer waits for the scan: scans run on worker threads of their own.
- Folders to index must be full paths such as `D:\Data`. Other entries, in the dialog or in `settings.toml`, are reported instead of being scanned relative to the folder everything happened to start in.

## [0.1.0] - 2026-12-09

### Added

- Search as you type over file and folder names: case-insensitive, every space-separated term must match, and a term containing `\` or `/` matches the full path.
- Sortable Name, Path, Size and Date Modified columns; clicking a header again reverses the order.
- Parallel indexing of the configured folders, or of every drive, with user rights only. Junctions are listed but not followed, and unreadable folders are counted in the status bar.
- Settings for folders to index, excluded names and paths (globs), and a light or dark theme, stored in `%APPDATA%\everything-index\settings.toml`. A settings file that does not load is reported and never overwritten.
- Command-line options `--minimized`, `--hidden`, `--help` and `--version`.
- Release builds for Windows x64 with a SHA-256 checksum.

[1.0.1]: https://github.com/tobiaswuerth/everything/releases/tag/v1.0.1
[1.0.0]: https://github.com/tobiaswuerth/everything/releases/tag/v1.0.0
[0.7.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.7.0
[0.6.1]: https://github.com/tobiaswuerth/everything/releases/tag/v0.6.1
[0.6.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.6.0
[0.5.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.5.0
[0.4.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.4.0
[0.3.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.3.0
[0.2.1]: https://github.com/tobiaswuerth/everything/releases/tag/v0.2.1
[0.2.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.2.0
[0.1.0]: https://github.com/tobiaswuerth/everything/releases/tag/v0.1.0
