# Security

## Supported versions

Only the latest release receives fixes. Updating means replacing `everything.exe`; the data folder is upgraded on the next start.

## Reporting a vulnerability

Report it privately through [GitHub's vulnerability reporting](https://github.com/tobiaswuerth/everything/security/advisories/new), not in a public issue. Include the version (`everything.exe --version`), the Windows version, and the steps or file that shows the problem. A fix is released with an advisory that credits you unless you prefer otherwise.

## Scope

everything runs with the rights of the user who starts it and never asks for administrator rights. It reads file names, sizes and dates below the folders it indexes. Besides deleting what you choose to delete, it writes only its data folder (`%APPDATA%\everything-index`) and, when Start at sign-in is changed in Settings, the value `everything-index` in the current user's list of startup programs (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), deleting with each change the value of the same name that Task Manager may have set under `...\Explorer\StartupApproved\Run`. It makes no network connections.
