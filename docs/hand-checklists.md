# Hand checklists

Checks that need a person (a permission prompt, a real hotspot, a real pointer). Each milestone in the ledger ([`plan.md`](plan.md)) that is `blocked` on one is `done` once its list here has passed.

## M8 hand checklist

1. **Energy against `powermetrics`.** `powermetrics`' per-process figure is an energy impact score, not energy, so the totals are compared. With the installed app running, run `sudo powermetrics --samplers cpu_power -i 60000 -n 5` and, over the same five minutes, `soroband top --by energy --for 60 --json` once a minute. For each minute, add every app's `energy_nj`, divide by the `seconds` and by 10⁹ for watts, and compare with that minute's `CPU Power`: if they disagree by more than 20%, energy stays stored but is not shown (`plan.md`, M8).

## M7 hand checklist

1. **Second account.** On a second macOS user account, download the DMG (the artifact of a `Release` run started by hand on `main`, or the release), drag Soroband to Applications, open it and click Open Anyway once: the menu bar item shows. Link the command (`mkdir -p ~/.local/bin && ln -sf /Applications/Soroband.app/Contents/Helpers/soroband ~/.local/bin/soroband`) and run `~/.local/bin/soroband version`: note whether macOS blocks the command inside the approved app.
2. **Location after an update.** With a release install, allow Location, then update to a second build (an agent stages one with `SOROBAND_RELEASE_URL` pointing at a `file://` release of a newer tag) while Soroband runs: it quits, is replaced and opens again in the real `/Applications` (App Management may ask). Note whether Settings › General › Wi‑Fi names still reads Allowed, and write it in CHANGELOG's 0.1.0 section.
3. **Fresh agent.** The README's prompt points at `main` and the latest release, so: the source route once #54 is merged; the release route once v0.1.0 is published (before it, the same check runs against the branch's `docs/agents/install.md` with a hand run's DMG in place of the download). In a new agent session on a Mac or account without Soroband: Soroband ends running.

## M5 hand checklist

The user runs these on a build of `main`: the installed one (`scripts/install.sh`, then `soroband config set island on`), or a Debug build (`scripts/verify/run-app.sh`, then the same with the Debug `soroband`, `core/target/debug/soroband`), which the debug commands below need.

1. **Peek by hand.** Rest the pointer on the notch: after about 0.4 s the peek opens with today on this network and the top apps; it stays open while the pointer is on it and closes about 0.4 s after the pointer leaves. Sweep the pointer across the notch quickly: nothing opens.
2. **Look and feel.** Fire each moment (`open -g -a <app> "soroband-debug://fire-moment?kind=hog"`, and `joined`, `left`, `background`, `transfer`, `peek`) and compare its growth, content fade and close with the SwiftUI prototype (`prototypes/ui-spike`, ⇅ in its popover). Try Settings › Island › Style both ways.
3. **The hog's buttons.** Open Music, switch to a simulated hotspot (`soroband-debug://simulate-network?id=phone&kind=hotspot`) and fire a hog: Pause until off hotspot quits Music, and Music opens again after `soroband-debug://simulate-network` (back on the real network). Fire another: Ignore Music adds it to Settings › Island › Ignored apps; Details opens History on today with Music expanded.
4. **Notifications.** Turn the island off in Settings › Island and fire a hog: macOS asks once to allow notifications; allowed, the hog arrives as a notification.
5. **Full screen.** Put an app full screen on the built-in display and fire a joined and a hog: only the hog shows. Set "While an app is full screen" to Hide the island: neither shows.
6. **A real hotspot.** Join the iPhone's Personal Hotspot: network joined opens, then the hotspot meter beside the notch; back on Wi‑Fi, network left shows the session's bytes and top app.
7. **Settings by hand.** In Settings › Island, each switch, stepper and menu changes `soroband config get` at once (for example `island_hog_mb` after the stepper).

## M6a hand checklist

The user runs these, on a build of `main` (`scripts/install.sh`, or `scripts/verify/run-app.sh` for a Debug build).

1. **Click.** Click the menu bar item: the popover opens under it; close it and click again before the linger runs out (an hour unless `ui_linger` is set): it opens as fast as before.
2. **Click after the linger.** Quit the UI process (`kill <pid of the --ui process>`, as after an idle hour) and click the item: the popover opens, later than in step 1. Close it, quit the UI process again, and click twice quickly: it opens, and the second click closes it, as on `main`.
3. **Toggle and click-outside.** With the popover open, click the item: it closes and stays closed. Open it and click elsewhere (the desktop, another app's window, the empty menu bar): it closes, and an app you clicked into keeps the keyboard. Open it and press Escape: it closes, from the menu bar's overflow too.
4. **Keyboard and focus.** Open the popover: it takes the keyboard (Escape works; Tab moves between its controls), and the app you were typing in gets the keyboard back when it closes. Starting the UI process never takes the keyboard from the app you are typing in. Opened from the menu bar's overflow it takes the keyboard too.
5. **⌘,.** With the popover or History in front, ⌘, opens Soroband Settings. The gear in the popover opens Settings too; History… opens History in front.
6. **Settings reach the menu bar.** In Settings › Menu Bar pick another reading and style: the menu bar item follows each change at once. Rename a network in Settings › Networks: the popover shows the new name.
7. **The item moves.** With the popover open, change the menu bar item's width (Settings › Menu Bar, add a reading) or plug in or unplug a display: the popover stays under the item. On a Mac with several displays, click the item on each display: the popover opens on that display.
8. **It goes away.** Close every window: after the linger (`ui_linger`, an hour unless set) the `--ui` process is gone; with `ui_linger` set to `always` (`soroband config set ui_linger always`, or `core/target/debug/soroband` for a Debug build) it stays. Quit Soroband with the popover's power button: both processes are gone.

## M4 hand checklist

1. **History from the popover.** Click the menu bar item, then History…: the History window opens in front, on this month, and takes the keyboard (agents can only open it in the background).
2. **Ranges and networks by hand.** Click Day, Week, Month, Year, All Time, previous, Today and next; pick a network in the sidebar and All Networks again; hover a bar (tooltip) and a heatmap cell (its value in the card's header); click an app to see its network split.
3. **Export CSV.** Click the export button, save, and open the file: one line per hour, network and app of the range shown.
4. **It goes away.** With `ui_linger` on a time (not `always`), close every Soroband window: after the linger this build's UI process is gone (`pgrep -fl -- '--ui'` lists no process from this build's path; an installed or other worktree build may run its own).

## M0 hand checklist

Location access is shown in **Settings › General › Wi‑Fi names**: open Settings with the gear button at the bottom of the popover (click the menu bar item to open the popover). The row reads **Allowed: Wi‑Fi networks show their names** or **Not allowed: Wi‑Fi networks show as “Wi‑Fi”**.

1. **Menu bar item.** Look for the Soroband item in the menu bar: a network icon and today's total on the current network. On this Mac it sits behind the notch; hide or quit another menu bar item to make room, then confirm it shows.
2. **Location permission across a rebuild, ad hoc signature.** From the repository root:
   1. `scripts/install.sh --adhoc`, then open Settings › General › Wi‑Fi names. If it shows **Allow…**, click it, then **Allow** in the macOS prompt. If it shows **Open Location Settings…** (Location was already answered for this build), click it and turn Soroband on in System Settings › Privacy & Security › Location Services. The **Welcome to Soroband** window offers the same button only at a launch where it has never been shown and Location was never answered, which a reinstall on this Mac does not reset. Wi‑Fi names now reads **Allowed**.
   2. `scripts/install.sh --adhoc` again, then open Settings › General. Note whether Wi‑Fi names still reads **Allowed**. Expected: it does not, because an ad hoc designated requirement is the build's cdhash.
3. **Location permission across a rebuild, stable signature.**
   1. `scripts/install.sh`, then allow Location access again with **Allow…** (or **Open Location Settings…**) in Settings › General › Wi‑Fi names (the signature changed, so this one is expected).
   2. `scripts/install.sh` again, then open Settings › General. Expected: Wi‑Fi names still reads **Allowed**. If it does not, the stable signature does not carry the permission and M0's signing approach needs rework.

## M2 hand checklist

1. **Location permission, so Wi‑Fi is named.** `scripts/install.sh`, then allow Location access: **Allow Location Access** in the Welcome to Soroband window, **Allow…** under Show Wi‑Fi names in the popover, or **Allow…** in Settings › General › Wi‑Fi names, then **Allow** in the macOS prompt. Within a few seconds `soroband today` lists the Wi‑Fi under its name, and so does Settings › Networks. The "Wi-Fi" network seen before the permission is gone: its usage is under the Wi‑Fi's name.
2. **Real hotspot switch.** On Wi‑Fi, note `soroband today --json`. Join the iPhone's Personal Hotspot and run `/usr/bin/curl -o /dev/null https://speed.cloudflare.com/__down?bytes=20000000`. Rejoin the Wi‑Fi. Then check:
   - `soroband apps --network "<iPhone's name>" --json` shows curl at about 20,000,000 B.
   - `soroband today --json` lists the iPhone with `"kind": "hotspot"`.
   - The Wi‑Fi's `interfaces.rx` grew by much less than 20 MB.
3. **Wi‑Fi without its name.** With Location off for the app, join a Wi‑Fi network. Within a few seconds `soroband debug state --json` (Debug build) shows a `wifi-router:` key, never `wifi-interface:`; a second such network gets its own key.

## M3 hand checklist

1. **Install the dogfood build.** `scripts/install.sh`. The installed app replaces `/Applications/Soroband.app`; quit any other Soroband first so only one item shows.
2. **Popover by hand.** Click the menu bar item: the popover opens under it; click elsewhere and it closes; open it and click the item again: it closes and stays closed. Switch Apps and Networks, flip All networks, click the gear (Settings opens), and the power button (Soroband quits; reopen it).
3. **Settings by hand.** In Menu Bar, pick readings, reorder them, try each style and Count today on: the menu bar item follows each change, and Revert Changes restores what it showed when the pane opened. In General, set A new day starts at to another hour and back. In Networks, rename a network and press Return, and pick a color: the popover shows the new name and color, and an open History window shows them once another range or network is picked in it.
4. **Launch at login.** Turn on Open at login in Settings › General. System Settings › General › Login Items lists Soroband. Log out and in: Soroband starts. (Debug builds outside `/Applications` report "macOS cannot find this copy", so this needs the installed build.)
5. **First run.** If Location was never answered for the installed app, the Welcome window opens once at launch; Allow Location Access shows the macOS prompt.
6. **⌘,** with the popover or Settings in front opens Soroband Settings, not an empty window.
7. **The week.** Use it daily for a week; write each issue into the ledger's follow-ups.
