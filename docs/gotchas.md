# Gotchas

Things learned the hard way that no file or config will tell you. Read the section on the area you are changing.

**Kernel statistics socket**
- Poll replies arrive in chunks. Each chunk ends with a `SUCCESS` message; the `CONTINUATION` flag on it means "poll again with the same context". Stopping at the first `SUCCESS` loses most flows.
- Do not enable `PROVIDER_NOZERODELTAS` or `SUPPRESS_BORING_POLL`: flows idle at startup then never get a baseline and later report their whole lifetime (one Chrome connection added 22.7 MB that never crossed the interface).
- macOS 27 sends a 360-byte TCP descriptor; XNU source for macOS 26 (`bsd/net/ntstat.h`, xnu-12377) says 344. Fields up to the process name (offset 260) match. Never trust a struct size from source; check it per provider at runtime.
- The domain-name extension returns nothing to an unprivileged client.
- Userland TCP, UDP and QUIC providers returned no flows on this Mac; all traffic came through the kernel providers.
- Flow totals run below the interface counter because headers and acknowledgements are not part of a flow's bytes: 8–9% during a bulk download, about 22% on an idle minute.
- A flow's `rxbytes` includes duplicate bytes from retransmission; `nstat_counts` carries them separately at offset 112 of the update message (`nstat_rxduplicatebytes`, a `u32`). That counter misses some re-received bytes on a lossy network (likely partially overlapping segments): beyond the body and the reported duplicates, a clean 20 MB download carries about 33 KB of TLS and HTTP framing, a lossy one 59–234 KB.
- The kernel sends at most about 100 sources per chunk of a poll reply; 200 extra connections gave 2–3 chunks per poll.
- `com.apple.WebKit.Networking` flows carry the app that owns the web view as the effective pid.
- With `USE_UPDATE_FOR_ADD` the kernel still sends 32-byte `SRC_ADDED` messages (type 10001); the engine ignores them.
- GitHub's `macos-latest` runner is macOS 26, so CI runs the engine in its interface-only fallback; tests that touch the live kernel must accept both modes.

- macOS 27 hides the ARP table from non-system binaries: `sysctl` `NET_RT_FLAGS` with `RTF_LLINFO` returns nothing, and a copy of `/usr/sbin/arp` prints nothing. The router's address is in the System Configuration store (`scutil`, `show State:/Network/Service/<id>/IPv4`, key `ARPResolvedHardwareAddress`).
- A short `curl` often exits before its first poll, so the engine credits it as `process:curl` (no path). Match curl by name, not by `/usr/bin/curl`, outside `traffic.sh`.

**Interface counters**
- `NET_RT_IFLIST2` (and `getifaddrs`) give an unprivileged process counters wrapped to 32 bits and rounded to whole kilobytes on macOS 27 (en0: 3,785,922,560 against `netstat`'s 119,750,039,878). Read `net.link.generic` `IFDATA_GENERAL` per interface index instead.

**SwiftUI on macOS**
- A view's hover fires anywhere in its frame, not its shape (SwiftUI's `onHover`, AppKit's tracking areas alike). The island's panel is 560 pt wide, so `IslandView` tests the pointer against the island's outline (`islandPath`).
- In `prototypes/ui-spike`, objects shared between the `MenuBarExtra`, windows and an `NSPanel` must be single instances owned outside SwiftUI state (static or injected). `@State` read in `App.init` gave the panel a different instance from the popover, so moments never reached the island.
- Transparent pixels of a borderless, non-opaque panel pass clicks through, which is what lets the island panel sit over the menu bar.

**Building**
- Xcode 27's `lipo -verify_arch` takes one arch; a second is read as a file name (`requires exactly one input file`). Xcode 26 on CI accepts both. `package.sh` checks each arch on its own.
- Homebrew's `rust` has only the host's standard library. Homebrew's `rustup` is keg-only: put `/opt/homebrew/opt/rustup/bin` first in `PATH` for universal builds.
- `xcodebuild test` launches the app as the test host, so a test run shows a second Soroband item for a moment. Unless `SOROBAND_DATA_DIR` is set, the test host keeps its database and settings in a new `Soroband Tests <UUID>` directory under the temporary directory (`Core.isolateTestHost`).
- Linking the core built with Homebrew's `rust` warns that its standard library objects were built for macOS 27 while the app targets 14; rustup's standard library does not. Use rustup for anything that ships.
- `cargo-mutants` is in `~/.cargo/bin`, which is not on `PATH` by default.
- `cargo mutants` on the meter module and the C API reports 8 or 9 timeouts, which it counts apart from caught and missed: 8 mutants make a loop never end (`Engine::tick`, `ntstat::messages`, the `Recorder` and `Replay` `recv`, `SystemHost::drain_wakeups`, `copy_c_string`), and Rust tests have no per-test timeout to fail them. The ninth, `SystemHost::set_wakeable` → `()`, is caught after about 48 s, at the auto-set timeout (48–49 s with `-j 4`), so it lands on either side. Keep that timeout: a lower one turns slow misses, such as `Running::wake` (20 s), into timeouts.
- Homebrew's `rust` is first on `PATH`, so `rustup run 1.85.0 cargo` still builds with Homebrew's newer `rustc`. To build on the declared `rust-version`, put that toolchain's directory first: `PATH="$(dirname "$(rustup which --toolchain 1.85.0 rustc)"):$PATH" cargo test --workspace --manifest-path core/Cargo.toml` from the repository root.

**Verifying**
- A test that blocks a Swift concurrency thread (a semaphore in a read run by a `Task`) can hang the whole test run: those threads are one per CPU, 3 on CI's runner and 12 on this Mac, so it hangs on CI only. Blocking work runs on `BlockingWork`'s Dispatch threads. `TEST_RUNNER_LIBDISPATCH_COOPERATIVE_POOL_STRICT=1 xcodebuild … test` runs the tests with one such thread, where a blocked one hangs every time.
- A copy of a system binary (`/bin/cat`, `/usr/bin/true`) at an app bundle's `Contents/MacOS` is held at exec or killed on this Mac, and so is the helper beside it; `tests/update.rs` compiles its stand-ins with `cc` instead.
- A process a test spawns and never reaps stays a zombie that `kill -0` still finds; reap it in a thread, as launchd reaps an app.
- Each worktree's Debug build registers the `soroband-debug://` scheme. `open "soroband-debug://…"` can launch another worktree's build, and every running Debug app answers `soroband debug state` and writes the same state file. Send URLs with `open -g -a <this build's Soroband.app>`, check the `pid` in `debug state`. `run-app.sh` stops only this worktree's `Soroband.app` and leaves other worktrees' Debug apps running. `networks.sh` ignores answers without a `network`.
- Every running Debug UI process answers `soroband debug history`, as every menu bar process answers `debug state`: with two builds running, check the answer's `pid` against the UI process's and ask again until it matches.
- `cliclick kp:esc` posts no key event on macOS 27, so the app never sees it. Post a key with a `CGEvent` made from `CGEventSource(stateID: .hidSystemState)` and `post(tap: .cghidEventTap)`, only while your own build is frontmost.
- With the item in macOS 27's menu bar overflow, `cliclick c:1190,11` on « expands it on the built-in display (a click at x 1180 lands on empty menu bar); each build's item frame is then in `soroband debug state` (`Item-0`). The popover timer's (`scripts/verify/clicktime.swift`) readings change between sessions: M6a's last paired run read warm medians of 250–271 ms, and M6b's, later the same day, read each warm open near 350 or 640 ms and each cold one near 520 or 800 ms, in `main` and the branch alike. Compare builds interleaved in one session, never against an older run.
- A copy of `/usr/bin/curl` outside `/usr/bin` does not run, so `traffic.sh` identifies `/usr/bin/curl` and reports a run without judging it when another curl runs at the same time (other agents on this Mac use curl).

**Working on this Mac**
- `NSWorkspace.openApplication` with `createsNewApplicationInstance` drops the arguments of a second instance of the same app; `UIProcess` starts it with `Process` instead. A UI process started with `open` gets `/dev/null` as standard input and quits at once (it quits when its input closes); start it from the menu bar process, or with a pipe held open.
- A second instance of a menu bar (`LSUIElement`) app takes activation at launch, which would take the keyboard from the user's app before anything shows. The UI process sets `.prohibited` until it shows a window.
- On macOS 27.3.1 `NSEvent.addGlobalMonitorForEvents` can receive a real click on a window of the same process, with `event.window` set and `locationInWindow` relative to that window; clicks posted with `CGEvent` did not reproduce it. A handler for clicks outside the app checks `event.window == nil`.
- On macOS 27 a tracking area on an `NSStatusItem`'s button never fires, with the item in the bar or in its overflow: MenuBarAgent draws the item. `NSEvent.addGlobalMonitorForEvents(matching: .mouseMoved)` and a listen-only `CGEventTap` do see pointer moves, but each costs the process about 37 µs a move, whatever the handler does.
- The menu bar process and the UI process run the same executable and both answer to its path: `pgrep -f "^<app>/Contents/MacOS/Soroband"` finds both; add `$` for the menu bar process alone. A `soroband-debug://` URL may reach either; the UI process hands it to the menu bar process.
- Neither process ignores `SIGPIPE`, and each writes to the other's pipe: both pipes' write ends set `F_SETNOSIGPIPE`, so a write to a process that died fails instead of killing the writer.
- `open -g <app> "soroband-debug://…"` hands the URL to the app as a document, which the app ignores; the URL needs `open -g -a <app> "soroband-debug://…"`.
- On macOS 27 status items have no window of their own: `MenuBarAgent` draws the whole menu bar, and an `NSStatusBarWindow`'s `windowNumber` (for example `4294967296`) is not a CGWindowID, so `screencapture -l` cannot capture one item. Use `screencapture -R` with the `rect` from `soroband debug state --json`, or `open -g -a <this build's Soroband.app> "soroband-debug://capture-status-item"` when the item is hidden.
- `NSImageRep.draw(in:)` composites with `.copy`; drawing a transparent bitmap over a fill needs `draw(in:from:operation: .sourceOver …)`.
- On macOS 27 every change of a status item's title redraws a "replicant" copy of the item for each display (`-[NSStatusItem _updateReplicants]`, an `NSView` cache-display each): about 18 ms of the main thread on a four-display Mac. Budget the menu bar text's change rate, not just its poll rate.
- The user works on this Mac while agents run the app, so nothing an agent does may bring Soroband to the front: an active Soroband takes the keyboard from whatever the user is typing in. `open` without `-g` does, so every `open` of a Debug build or a `soroband-debug://` URL passes `-g`. With `-g` the popover, Settings, History and the Welcome window still open, without making Soroband the front app or taking the keyboard (only a click on the menu bar item, or the Welcome window at a launch, activates it: `UIRequest.activates`), and `screencapture -l` captures them; `soroband-debug://capture-window?number=<n>` renders any window in-process.
- `ImageRenderer` leaves out AppKit-backed controls (switches, segmented pickers, pop-up buttons). `app/SorobandTests/Snapshot.swift` renders snapshots through an `NSHostingView` in an offscreen window instead.
- Agents click the real pointer with `cliclick` (installed with Homebrew) and `scripts/verify/clicktime.swift`, because the user has granted T3 Code Accessibility permission; under another agent app, neither can click until that app is granted it. A pointer test moves the user's pointer, so it runs only when the user agrees, and sends keys only while the agent's own build is frontmost. Verify UI by rendering windows and capturing them with `screencapture -l <windowNumber>` (`prototypes/ui-spike/snapshot.sh` does this for the prototype). `SOROBAND_DEMO=<momentKind>` fires a moment at launch for a real-notch screenshot.
- A tool that posts key events must post each key's release too: a ⌘ posted without its key-up stayed held for the whole system for 20 minutes (#51), so the user's own clicks and keys acted as ⌘-clicks. Stop a pointer run when the window layout changes under it; its clicks then land in whatever took the place.
- Another worktree's Debug build can cover the menu bar's « chevron with its island panel while the island is expanded (M5), so this build's item in the overflow cannot be clicked; wait until that build's island is at rest (its `debug state`), never click it.
- The menu bar is crowded; a new status item sits behind the notch (the Soroband item did in M0).
- macOS refuses notifications, without asking, for an app under `/private/tmp` (`UNErrorDomain` 1; `usernoted` logs "Failed to find or validate client"). Test them from a build in the worktree's `build/`; an ad hoc signature is fine. The refusal can stay stored as denied for that bundle identifier, which only the user can change in System Settings.
- Streaming `nettop` (`-L 0`) costs more than a full CPU core; keep it out of any measurement path.
- An `NSWorkspace` file icon shown in an `NSImageView` decodes its 1024-pixel image (4 MB) even at 24 pt, and the process keeps that memory after the view is gone. Draw it once into a bitmap of the size shown (`PeekView.rasterized`).
- Replacing an `NSTrackingArea` under the pointer sends no `mouseExited`, so hover state set by the old area outlives it. Look where the pointer is after replacing one (`IslandView.show`).
- A pointer can leave the island without `mouseExited` arriving, so while it is on the island a 1 s check looks for it.

**GitHub**
- The `main` ruleset requires the Core and App checks and resolved threads. A PR stacked on another PR's branch keeps that branch as its base; before merging the lower PR, retarget the stacked one with `gh pr edit <n> --base main`, so deleting the merged branch cannot close it.
- Force-pushing is refused for agents on this Mac; bring a branch up to date by merging `main` into it.
