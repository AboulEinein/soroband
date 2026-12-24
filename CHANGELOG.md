# Changelog

Every release of Soroband. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/). The release workflow publishes each version's section below as its GitHub release notes, and refuses a section that is not dated or still holds a `TODO(release)`.

## [0.1.0] - Unreleased

The first release.

### Added

- **Menu bar item.** Today's usage on the network you are on, with the Soroband glyph. Up to four readings (today's total, download, upload, live download or upload speed, CPU, memory, disk), stacked, labeled or inline, counting the current network or every network.
- **Appearance.** Soroband's windows can follow macOS or stay light or dark, and take macOS's accent color or one of eight from Soroband's icons (Settings › Appearance, or `appearance` and `accent`).
- **Keep windows ready.** The popover, Settings and History stay ready for 10 or 30 minutes, 1 or 4 hours, or always after the last one closes, so the popover opens in about a tenth of a second, at about 50 MB of memory (Settings › General, `soroband config set ui_linger 30m`).
- **App icon.** Soroband's icon in the Dock, in Finder and in About can be any of its 13 icons: Graphite (the default), Indigo, Plum, Light, or Hairline in nine colors (Settings › Appearance › App Icon, or `app_icon`). Finder shows it as a custom icon on the app, which `codesign --verify --strict` then reports as an unsealed file; an update brings it back at the next launch.
- **Popover.** Gauges for CPU, memory and disk, and under them the apps behind the picked one, now or today. What macOS itself uses is one line under the list, and today's data on the current network one line at the bottom.
- **What takes up the disk.** Space by app, with its data, and by folder, measured in the background and then kept up to date (`soroband disk`). Full Disk Access is optional and lets it count protected folders.
- **Warnings.** One macOS notification when memory runs low, the start-up disk is nearly full, or an app holds two cores or more for 10 minutes (Settings › Resources, or `warnings`).
- **History.** Day, week, month, year and all time, for data (per network or across all of them), CPU, memory, disk and energy: a chart, the apps, a weekday-by-hour heatmap, and CSV export of the data. Usage is kept forever, per hour and per app; the last 7 days of CPU, memory and disk also minute by minute (`resource_minutes_days`).
- **Networks.** Wi‑Fi (by name once Location access is allowed, by its router until then), Ethernet (by its router) and iPhone hotspots are told apart and metered on their own. Each network can be renamed and given a color.
- **A peek at the notch** (off until turned on). Rest the pointer on the notch for CPU, memory and disk, the app using the most CPU and memory, and what is wrong while a problem lasts.
- **The `soroband` command.** `soroband today`, `soroband apps`, `soroband live`, `soroband top`, `soroband system` and `soroband disk` print usage, with `--json` for scripts and agents; `soroband config` lists and changes every setting, and the running app applies a change at once; `soroband update` installs the newest release.
- **Build stamp.** Settings › About and `soroband version` name the commit a build was made from and its branch: `Version 0.1.0 (412) · 16e85ce main`. About adds `-dirty` when the checkout had uncommitted changes.
- **Install guides for coding agents:** [`docs/agents/install.md`](docs/agents/install.md) and [`docs/agents/configure.md`](docs/agents/configure.md).

### Known limitations

- **Counting data per app needs macOS 27.** Soroband reads the kernel's per-connection records only in the layouts it has seen on a real Mac. On macOS 14 to 26 it counts each network's total without the per-app breakdown, and the popover says so.
- **Not notarized.** Soroband is signed ad hoc, without a paid Apple Developer account, so macOS blocks the first launch of the downloaded app once: open System Settings › Privacy & Security and click Open Anyway. An app built from source opens without it.
- **Location access after an update.** Each release is signed ad hoc, so macOS treats an updated app as a new one. TODO(release): whether it asks for Location access again after `soroband update`, as tested.

[0.1.0]: https://github.com/AboulEinein/soroband/releases/tag/v0.1.0
