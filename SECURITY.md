# Security policy

## Supported versions

Only the latest release gets security fixes. Update with `soroband update` (`/Applications/Soroband.app/Contents/Helpers/soroband update` without the command linked), or `git pull && scripts/install.sh` for a build from source.

## Reporting a vulnerability

Report vulnerabilities privately through [GitHub Security Advisories](https://github.com/AboulEinein/soroband/security/advisories/new). Please do not open a public issue. You will get a reply within 7 days.

## What Soroband accesses

- Per-connection byte counters, process IDs and process names from the kernel's network statistics.
- The current network's name (needs the Location permission on macOS) and the router's hardware address, to tell networks apart.
- Each app's CPU, memory, disk and energy counters, and the Mac's memory and free disk space.
- The names and sizes of files and folders on the start-up disk, for the list of what takes up the space, once you start measuring it. It never opens a file. Without Full Disk Access it leaves out the folders macOS protects.
- Its own files in `~/Library/Application Support/Soroband`: a SQLite database, the settings, and the sizes of folders of 50 MB or more, which only your user can read.

Soroband does not read packet contents or file contents. It makes no network requests of its own, except `soroband update`, which downloads the newest release from GitHub when you run it.
