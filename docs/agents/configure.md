# Configuring Soroband: instructions for coding agents

Soroband keeps its settings in `~/Library/Application Support/Soroband/settings.json`. Change them with the `soroband` command, not by editing the file: the command checks each value against the setting's type and range, writes the file atomically, and tells the running app, which applies the change at once without a restart.

## Commands

```sh
soroband config list                  # every setting: value, type, range, default, description
soroband config list --json           # the same as a JSON array
soroband config get reset_hour        # prints the value alone, for scripts
soroband config get reset_hour --json # the value with its schema
soroband config set reset_hour 4      # prints "reset_hour = 4"
```

`soroband config list --json` is the authority on which settings exist. Each entry has `key`, `type`, `default`, `value`, `is_default`, `description`, and `problem` when the file holds a value Soroband cannot use (it then uses the default and says why). An `integer` setting also has `min` and `max`; a `choice` setting has `options`, the words it accepts; a `list` setting has `options` and `max`, how many of them it takes; a `names` setting has `max` and takes any names without a comma.

Exit status: 0 on success; 2 for an unknown key or a value outside the setting's type or range (nothing is saved); 1 when the settings file cannot be read or written. An unreadable `settings.json` is never overwritten: the command reports it, and you should show the user the error and ask before deleting or fixing the file.

## Settings

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `reset_hour` | integer 0–23 | 0 | Hour of the day, local time, when "today" starts again. History is not affected: changing it only moves the start of today. |
| `resource_minutes_days` | integer 1–90 | 7 | Days the minute-by-minute record of the system gauges and the busiest apps is kept. Hourly resource usage is kept forever. |
| `resources` | choice: `on`, `off` | `on` | Whether Soroband meters each app's CPU, memory, disk and energy and the system gauges. `off` stops the reading and hides every view of it. |
| `resource_measures` | list: `cpu`, `memory`, `disk`, `energy`, separated by commas, or `none` | `cpu,memory,disk,energy` | The resources the popover, History and the menu bar show. |
| `resource_cpu` | choice: `percent`, `cores` | `percent` | How the CPU reads now: the share of all cores that is busy, or how many cores' worth. |
| `resource_memory` | choice: `used`, `free`, `pressure` | `used` | What the memory reading shows. `pressure` is the share of memory macOS does not count as available, always a percent. |
| `resource_memory_unit` | choice: `amount`, `percent` | `amount` | Whether used or free memory reads as an amount or a percent of the installed memory. |
| `resource_disk` | choice: `used`, `free` | `free` | Whether the disk reading shows used or free space. |
| `resource_disk_unit` | choice: `amount`, `percent` | `amount` | Whether the disk reads as an amount or a percent of the volume's size. |
| `resource_disk_volume` | an absolute path | `/` | The volume the disk reading shows, by its mount point (`/Volumes/<name>` for another disk). While it is not mounted, the start-up disk is shown. |
| `warnings` | list: `cpu`, `memory`, `disk`, separated by commas, or `none` | `cpu,memory,disk` | The problems Soroband sends a macOS notification for: an app holding 2 cores or more for 10 minutes, memory running low, the start-up disk nearly full (under 10 GB). The popover and the peek say so while it lasts. |
| `menu_bar_scope` | choice: `network`, `all` | `network` | Whose usage today the menu bar item counts: the current network's or every network's. |
| `menu_bar_readings` | list: up to 4 of `total`, `download`, `upload`, `speed_down`, `speed_up`, `cpu`, `memory`, `disk`, separated by commas, or `none` | `cpu` | What the menu bar item shows beside its icon, in order: today's total, download or upload, the live download or upload speed, or the CPU, memory or disk reading. `none` leaves the icon alone. Example: `soroband config set menu_bar_readings download,upload`. |
| `menu_bar_style` | choice: `stacked`, `labeled`, `inline` | `stacked` | How the readings are drawn: in pairs, the first on top, in a smaller size; each under a small caption; or on one line. |
| `ui_linger` | choice: `10m`, `30m`, `1h`, `4h`, `always` | `1h` | How long the process that draws the popover, Settings and History keeps running after its last window closes, or `always`. While it runs the popover opens in about a tenth of a second and Soroband uses about 50 MB more memory; after it quits, the next click takes about 0.4 to 0.6 seconds. Settings › General › Keep windows ready. |
| `appearance` | choice: `system`, `light`, `dark` | `system` | Whether Soroband's windows (the popover, Settings, History, the Welcome window) are light or dark: as macOS is, or always light or dark. The island at the notch stays dark. |
| `accent` | choice: `system`, `coral`, `amber`, `emerald`, `teal`, `sky`, `indigo`, `plum`, `rose` | `system` | The color of selections and highlights in Soroband's windows: macOS's accent color, or one of the colors of Soroband's icons. |
| `app_icon` | choice: `graphite`, `indigo`, `plum`, `light`, `hairline-coral`, `hairline-indigo`, `hairline-teal`, `hairline-emerald`, `hairline-amber`, `hairline-rose`, `hairline-sky`, `hairline-graphite`, `hairline-paper` | `graphite` | Soroband's icon in the Dock, in Finder and in Settings › About. Finder shows it only when this account can change the app (`/Applications/Soroband.app` installed by another user keeps the default there); the icon is written into the app as a custom icon, which `codesign --verify --strict` then reports as unsealed content. Example: `soroband config set app_icon hairline-teal`. |
| `island` | choice: `on`, `off` | `off` | Whether resting the pointer on the notch shows CPU, memory and disk, and the app using the most CPU and memory. Needs a display with a notch. |
| `island_style` | choice: `seamless`, `clear` | `seamless` | How the island opens: over the menu bar beside the notch, or notch-wide in the menu bar and wider only below it. |

The app's Settings window changes the same settings, with the same checks. Launch at login is not a setting here: macOS keeps it (System Settings › General › Login Items), and the app's Settings window turns it on and off.

## Checking usage

The same command reads the usage the app records:

```sh
soroband today --json                  # today per network: apps' bytes and what crossed the network, less local-network traffic
soroband apps --network Home --json    # today's apps on one network (by id, or by name in any case)
soroband apps --json                   # today's apps on all networks
soroband system --json                 # CPU busy share, memory, swap, pressure and each volume's free space now
soroband top --by cpu --for 5 --json   # the busiest apps over the next 5 s (1–60), by cpu, memory, disk or energy
soroband disk --json                   # what takes up the start-up disk, by app and folder, as last measured; --measure brings it up to date first (about 10 minutes the first time)
soroband apps --by memory --json       # today's apps by CPU, memory, disk or energy, as the app stored them
soroband apps --by cpu --from 2026-11-01 --to 2026-11-07 --json   # the same over local dates
```

In the resource commands, `cpu_ns` and `billed_cpu_ns` are CPU time in nanoseconds, `disk_read` and `disk_written` bytes, `footprint` the memory footprint in bytes (in `apps --by`, its average over the span asked for, beside `footprint_peak`), and `energy_nj` nanojoules, `null` on a Mac whose kernel does not count energy. In `top`, `source` is `coalitions`, or `processes` with a `reason` when the numbers come from the user's own processes only; `apps --by` marks rows stored that way with `fallback`. The app stores resources once a minute, as it does bytes.

`--network` takes a network's id or its name. A value that is some network's id selects that network, even when another network is named the same, so pass the other network's id to pick it.

`rx` is bytes received, `tx` bytes sent. In `soroband today`, `interfaces` is what crossed the network less local-network traffic (Time Machine, AirPlay, a NAS) and `apps` is the part credited to apps; the difference is packet headers, acknowledgements and system traffic. The app writes to its database once a minute and whenever the network changes, so these commands can be up to a minute behind the menu bar.

## Before changing a setting

Tell the user what you will change and why, then run `soroband config set`. Confirm with `soroband config get <key>`.
