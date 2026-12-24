# Handover

Where the project stands. Keep it to about a page: replace what is out of date, never append a history.

## Current state

- **Built and merged:** M0 to M9 ([`plan.md`](plan.md), the ledger): per-app internet metering, network identity, storage, the menu bar item and popover, History, the Dynamic Island, and per-app CPU, memory, disk and energy (schema version 5).
- **Not released.** v0.1.0's workflow and DMG are ready; the tag waits for M7's hand checklist and the user's approval.
- **Processes:** the menu bar process (AppKit) meters and draws the menu bar item; a UI process of the same binary holds the popover, Settings and History, and quits after `ui_linger`.

## Direction

The product is moving from network use to the performance of the Mac: CPU, memory and disk first, the network second.

## Next action

1. **Attribution:** rows that expand: an app into the tools it started (`node`, `java`), and "macOS & Services" into its processes.
2. **Popover:** three gauges (CPU, memory, disk) that pick the list below them, now or today, with the network as one line at the bottom; the user picked it (2026-12-24). Under disk the list is what takes up the space, with a switch to what was read and written. The app does not measure disk space yet; how it can, and at what cost, is measured in `prototypes/disk-probe` ([`design.md`](design.md#prototypes)). Full Disk Access is asked for when the disk list is first opened.
3. **Warnings:** M10, as macOS notifications, with a line in the island's peek while the problem lasts.

Waiting for the user: the [hand checklists](hand-checklists.md), and whether History opening in 363–416 ms with no UI process running, over M4's 300 ms, is acceptable.

## Where things are

Read these when the work needs them, not at the start of a session.

- [`design.md`](design.md): architecture, performance budget, visual language.
- [`gotchas.md`](gotchas.md): traps in macOS, the build and the tools, by area.
- [`decisions.md`](decisions.md): the choices that still bind a change.
- [`follow-ups.md`](follow-ups.md): small known defects.
- [`verification.md`](verification.md): test rules and the tools that drive the app.
- [`review.md`](review.md): what review a pull request gets.
