# Soroband

**See what your Mac is busy with: CPU, memory, disk and data, app by app.**

[![CI](https://github.com/AboulEinein/soroband/actions/workflows/ci.yml/badge.svg)](https://github.com/AboulEinein/soroband/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/AboulEinein/soroband)](https://github.com/AboulEinein/soroband/releases/latest)
![macOS 14 or later](https://img.shields.io/badge/macOS-14%2B-blue)
[![MIT license](https://img.shields.io/badge/license-MIT-green)](LICENSE)

Soroband is a free, open-source macOS menu bar app. It shows which apps use the CPU and memory, what takes up the disk, and how much internet data each app used on each network, and it keeps that history for as long as you have it installed. The name is soroban, the Japanese abacus, plus bandwidth.

<p align="center">
<img src="docs/screenshots/popover.png" width="360" alt="The popover on CPU: gauges for CPU at 23%, 21.4 GB of memory used and 212 GB of disk free, above the apps using the CPU now, led by Xcode and Google Chrome">
<img src="docs/screenshots/popover-disk.png" width="360" alt="The popover on Disk: what takes up the space, led by Docker at 214 GB, opened to show its folders">
</p>

## Why

Activity Monitor shows what is busy at this moment, process by process, and forgets it. Soroband adds the processes up into the apps they belong to and keeps the numbers, so it can also answer "what slowed my Mac down this morning?", "what filled my disk?" and "what used my hotspot data?" after the fact.

## Features

- **Three gauges, one list.** Click the menu bar item for CPU, memory and disk. Click a gauge for the apps behind it, now or today.
- **What takes up the disk.** Space by app, with its data, and by folder. Soroband measures the disk once in the background, when you ask it to, then brings the list up to date in seconds. A switch shows what apps read and wrote instead.
- **Warnings, only when it matters.** One macOS notification when memory runs low, the disk is nearly full, or an app holds two cores or more for 10 minutes. Each kind has a switch.
- **Your choice in the menu bar.** Today's data, a live speed, CPU, memory or free disk space, up to four at once.
- **Data per app and per network.** Which apps used how much, on which network, and how networks compare. Downloads a system service makes for an app (the App Store, Software Update) are credited to that app.
- **History kept forever.** Day, week, month, year and all-time views of data, CPU, memory, disk and energy, each with a chart, the apps and a weekday-by-hour heatmap, and CSV export of the data.
- **Hotspot aware.** iPhone hotspots are recognized and metered on their own, so you know what you spent on your phone's data plan.
- **A peek at the notch (optional).** Rest the pointer on the notch for CPU, memory and disk, and the app using the most CPU and memory, also when the menu bar item is hidden. While a problem lasts, it says what is wrong.
- **Light.** Soroband reads the kernel's own per-connection byte counters every 5 seconds, and each app's CPU, memory, disk and energy once a minute. With today's total in the menu bar it uses about 0.1% CPU (0.11% measured on a Mac running many apps and agent shells), with the CPU, the default, about 0.1% more, and 16–18 MB of memory; the windows run in a second process, about 50 MB more, that quits an hour after the last one closes (Settings › General › Keep windows ready).
- **Scriptable.** The `soroband` command prints usage as tables or JSON and changes every setting, so you or a coding agent can query and configure it from the terminal.
- **Private.** Counters, names and sizes only: no packet contents, no file contents, no account, no analytics. Everything stays on your Mac.

<p align="center"><img src="docs/screenshots/history-cpu.png" width="800" alt="The History window on CPU in November 2026: 64 h 56 min of CPU time, a daily chart, the apps led by Xcode and Google Chrome, and a weekday-by-hour heatmap"></p>

<p align="center"><img src="docs/screenshots/history.png" width="800" alt="The History window on data in November 2026: 17.6 GB across five networks, a daily chart stacked by network, the top apps and a weekday-by-hour heatmap"></p>

<p align="center"><img src="docs/screenshots/island.png" width="480" alt="The peek under the notch: CPU now 86%, node 13%; memory used 26.4 GB, Google Chrome 8.7 GB; disk free 194 GB of 994 GB"></p>

## Install

Soroband needs macOS 14 (Sonoma) or later. Counting data per app needs macOS 27 for now: Soroband reads the kernel's per-connection records only in the layouts it has seen on a real Mac, and on macOS 14 to 26 it counts each network's total without the per-app breakdown, local-network traffic (a NAS, AirPlay, Time Machine) included.

### Download

1. Download `Soroband.dmg` from the [latest release](https://github.com/AboulEinein/soroband/releases/latest) and open it.
2. Drag **Soroband** to **Applications**, then open it from Applications.
3. Soroband is signed but not notarized by Apple (that needs a paid developer account), so macOS blocks the first launch. Open **System Settings › Privacy & Security**, scroll to Security, click **Open Anyway** next to "Soroband", and confirm. You do this once.
4. Optional, for the `soroband` command: `mkdir -p ~/.local/bin && ln -sf /Applications/Soroband.app/Contents/Helpers/soroband ~/.local/bin/soroband`

Each release lists the SHA-256 checksum of `Soroband.dmg`; `shasum -a 256 Soroband.dmg` prints the one you downloaded.

### With a coding agent

Paste this into Claude Code, Codex, Cursor or any other coding agent:

```text
Install Soroband on this Mac by following https://github.com/AboulEinein/soroband/blob/main/docs/agents/install.md
```

The agent asks which route you want (the release, or a build from source), checks the download's checksum, and walks you through the permissions.

### From source

Needs Xcode and Rust. An app you build yourself opens without the Open Anyway step, and keeps its Location permission across updates.

```sh
git clone https://github.com/AboulEinein/soroband && cd soroband && scripts/install.sh
```

The script builds the app for your Mac, signs it with a certificate it creates on your Mac, installs it into `/Applications` and the `soroband` command into `~/.local/bin`, and launches it.

### Location permission

macOS reveals the Wi‑Fi network's name only to apps with Location access. Click **Show name…** at the bottom of the popover to allow it, so your Wi‑Fi networks are told apart by name; Soroband never stores or sends your location. Without it, Wi‑Fi networks are told apart by their router instead and show as "Wi‑Fi" until you rename them.

### Full Disk Access (optional)

Only the list of what takes up the disk uses it. Without it that list leaves out Documents, Downloads, Photos, other apps' containers and the like, and shows them as one row. The Disk list offers it before it measures for the first time.

### Notifications (optional)

macOS asks whether Soroband may send notifications when the first warning comes up, not at launch.

### Update

- **Installed from a release:** `soroband update` downloads the newest release, checks its checksum and replaces the app. `soroband update --check` only says whether there is one. Without the command linked, run `/Applications/Soroband.app/Contents/Helpers/soroband update`.
- **Built from source:** `git pull && scripts/install.sh` in your clone.

### Uninstall

Quit Soroband (the power button in its popover), then:

```sh
rm -rf /Applications/Soroband.app ~/.local/bin/soroband
rm -rf ~/Library/Application\ Support/Soroband        # your history, settings and the disk list
```

A build from source also left its signing certificate in `~/Library/Keychains/soroband-signing.keychain-db`; remove it with `security delete-keychain ~/Library/Keychains/soroband-signing.keychain-db`.

## Use

Click the menu bar item for the popover, then a gauge for the apps behind it. The line at the bottom is today's data on the network you are on; click it for that network's history. **History** opens the picked gauge's history; the gear opens Settings, where you choose what the menu bar shows, which warnings you get, name and color your networks, and turn on the peek at the notch (Island).

Everything in Settings is also a `soroband` command, and the running app applies a change at once:

```sh
soroband today                           # today's usage per network
soroband apps --network Home             # today's apps on one network
soroband live                            # internet bytes per app, as they happen
soroband top                             # the apps using the most CPU now; --by memory|disk|energy
soroband apps --by memory                # today's apps by memory; also cpu, disk, energy, --from, --to
soroband disk                            # what takes up the disk, by app and folder
soroband system                          # CPU, memory, swap and free space now
soroband config list                     # every setting with its value and description
soroband config set reset_hour 4         # the daily counter starts at 04:00
soroband today --json                    # every query prints JSON for scripts and agents
```

[`docs/agents/configure.md`](docs/agents/configure.md) lists every setting.

## How it works

**CPU, memory and energy.** Once a minute, and more often while the popover is open or the Mac is busy, a small Rust core reads the counters macOS keeps for each app's group of processes, and adds them up per app, per hour.

**Disk space.** A short-lived process at background priority reads folder and file sizes, without opening a file, and saves the size of every folder of 50 MB or more. To bring the list up to date it measures again the folders that hold the most space in the fewest files, and walks the whole disk again only when the used space has moved by more than that explains.

**Data.** The core subscribes to the macOS kernel's network statistics (`com.apple.network.statistics`), which report the bytes of each connection along with the process that owns it. Soroband keeps only internet traffic on physical interfaces (Wi‑Fi, Ethernet, cellular; on macOS 14 to 26, which count network totals only, local-network traffic stays in), credits each connection to its app, and books the bytes to the network the Mac was on. Totals are stored per hour, per network and per app in a local SQLite database in `~/Library/Application Support/Soroband`, and each network's total comes from the interface counters: what apps cannot account for (packet headers, system traffic) shows as "Other / overhead".

The menu bar app is AppKit and SwiftUI, linked to the Rust core. The design, the measurements behind it and the performance budget are in [`docs/design.md`](docs/design.md).

## Privacy

Soroband reads counters (bytes, CPU, memory, disk, energy), process names, the network's name, and the names and sizes of files and folders. It never reads packet contents or opens your files, has no account and never sends your usage anywhere. The only time it connects to anything itself is `soroband update`, when you run it, to download the newest release from GitHub. See [`SECURITY.md`](SECURITY.md).

## Contributing

Bug reports, ideas and pull requests are welcome: see [`CONTRIBUTING.md`](CONTRIBUTING.md), which covers building, testing and the project's rules. Report security issues privately, as [`SECURITY.md`](SECURITY.md) describes. Changes are listed in [`CHANGELOG.md`](CHANGELOG.md).

| Path | Contents |
| --- | --- |
| `app/` | The menu bar app (AppKit and SwiftUI) |
| `core/` | The Rust core (meter engine, storage, settings) and the `soroband` command |
| `docs/` | Design, install guides for agents, and the project's working records ([`docs/README.md`](docs/README.md)) |
| `prototypes/` | Throwaway code that settled the design |
| `scripts/` | Build, install, packaging and verification scripts |

## License

[MIT](LICENSE)
