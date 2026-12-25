import Foundation
import Testing

@testable import Soroband

/// The menu bar process's side of the UI process, with a script standing in for Soroband: it says
/// it is ready, then writes every request it reads to a log.
@MainActor
struct UIProcessTests {
    private let anchor = CGRect(x: 1090, y: 1329, width: 87, height: 22)

    private func popover(_ seconds: TimeInterval = 0) -> PopoverRequest {
        PopoverRequest(anchor: anchor, requested: Date(timeIntervalSince1970: 1_793_000_000 + seconds))
    }

    private static let snapshot = UISnapshot(
        status: EngineStatus(networkID: 1), registry: [],
        menuBarLayout: .default, resetHour: 0, current: nil, connectedSince: nil)

    /// A stand-in that prints `events` once started, then logs what it reads. With `stateAnswer`,
    /// it answers each `dumpState` with it once `releaseAnswers` is called. With `firstStopsReading`,
    /// the first one started closes its standard input, then says it is ready and stays alive, as a
    /// UI process that hung or is dying. Closed first, so every write after `ready` fails: closed
    /// after, a write made in between lands in the pipe and nothing finds the process stalled.
    private final class StandIn {
        let script: URL
        let log: URL
        /// Made by the first one started (once its signal handling is set, where it has any).
        let started: URL
        private let released: URL
        /// An event to answer each request whose line contains the key.
        private let answers: [String: String]

        init(
            events: [UIEvent] = [.ready], stateAnswer: String? = nil,
            firstStopsReading: Bool = false, firstExitsBeforeReady: Bool = false,
            firstSaysReadyAfterItExits: Bool = false, answers: [String: UIEvent] = [:]
        ) throws {
            self.answers = try answers.mapValues { String(decoding: try JSONEncoder().encode($0), as: UTF8.self) }
            let directory = FileManager.default.temporaryDirectory.appending(path: "ui-stand-in-\(UUID())")
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            script = directory.appending(path: "Soroband")
            log = directory.appending(path: "requests.log")
            released = directory.appending(path: "released")
            let lines = try events.map { String(decoding: try JSONEncoder().encode($0), as: UTF8.self) }
            started = directory.appending(path: "started")
            let stopsReading = """
                if [ ! -e '\(started.path)' ]; then
                  touch '\(started.path)'
                  exec 0<&-
                  echo '\(lines[0])'
                  exec sleep 10
                fi
                """
            let exitsBeforeReady = """
                if [ ! -e '\(started.path)' ]; then
                  touch '\(started.path)'
                  exit 1
                fi
                """
            let saysReadyAfterItExits = """
                if [ ! -e '\(started.path)' ]; then
                  trap '(sleep 0.3; echo '"'"'\(lines[0])'"'"') & exit 0' TERM
                  touch '\(started.path)'

                  while true; do sleep 0.05; done
                fi
                """
            try """
            #!/bin/sh
            \(firstSaysReadyAfterItExits ? saysReadyAfterItExits : "")
            \(firstStopsReading ? stopsReading : "")
            \(firstExitsBeforeReady ? exitsBeforeReady : "")
            \(lines.map { "echo '\($0)'" }.joined(separator: "\n"))
            \(reader(stateAnswer: stateAnswer))
            """.write(to: script, atomically: true, encoding: .utf8)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: script.path)
        }

        private func reader(stateAnswer: String?) throws -> String {
            guard stateAnswer != nil || !answers.isEmpty else { return "exec cat > '\(log.path)'" }
            var cases = answers.map { "*\($0.key)*) echo '\($0.value)' ;;" }
            if let stateAnswer {
                let answer = String(decoding: try JSONEncoder().encode(UIEvent.debugState(stateAnswer)), as: UTF8.self)
                // Ends also once the test is over and its directory gone, so no loop outlives it.
                let wait = "while [ ! -e '\(released.path)' ] && [ -e '\(script.path)' ]; do sleep 0.02; done"
                cases.append("*dumpState*) (\(wait); echo '\(answer)') & ;;")
            }
            return """
                while IFS= read -r line; do
                  printf '%s\\n' "$line" >> '\(log.path)'
                  case "$line" in \(cases.joined(separator: " ")) esac
                done
                """
        }

        func releaseAnswers() { FileManager.default.createFile(atPath: released.path, contents: nil) }

        /// The requests read so far.
        var requests: [UIRequest] {
            let text = (try? String(contentsOf: log, encoding: .utf8)) ?? ""
            return text.split(separator: "\n").compactMap {
                try? JSONDecoder().decode(UIRequest.self, from: Data($0.utf8))
            }
        }

        deinit { try? FileManager.default.removeItem(at: script.deletingLastPathComponent()) }
    }

    private func until(_ condition: () -> Bool) async throws {
        for _ in 0..<300 where !condition() {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test func clicksWhileItLaunchesOpenThePopoverOnceItIsReady() async throws {
        let standIn = try StandIn()
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in })
        defer { ui.stop() }

        ui.send(.toggle(popover()))
        ui.send(.toggle(popover(0.4)))
        ui.send(.showSettings(tab: "networks"))
        try await until { standIn.requests.contains(.showSettings(tab: "networks")) }

        let shown = standIn.requests.filter { $0.showsWindow }
        #expect(
            shown == [.showPopover(popover(0.4)), .showSettings(tab: "networks")],
            "nothing showed before the second click, so it meant open too, not close, and its anchor is the latest")
        ui.send(.toggle(popover(5)))
        try await until { standIn.requests.contains(.toggle(popover(5))) }
        #expect(standIn.requests.last == .toggle(popover(5)), "once ready, a click toggles")
    }

    @Test func aClickWhoseUIProcessDiedBeforeReadyOpensThePopoverAtTheNextLaunch() async throws {
        let standIn = try StandIn(firstExitsBeforeReady: true)
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in })
        defer { ui.stop() }

        ui.send(.toggle(popover()))
        try await until { ui.phase == .stopped }
        try #require(ui.phase == .stopped, "the first UI process died before it was ready")
        try await Task.sleep(for: .milliseconds(200))
        #expect(ui.phase == .stopped, "nothing starts another one by itself")

        // The item moved meanwhile (another display, a wider reading).
        let moved = PopoverRequest(anchor: CGRect(x: 40, y: 1329, width: 120, height: 22), requested: .distantPast)
        ui.send(.toggle(moved))
        try await until { standIn.requests.contains { $0.showsWindow } }
        try await Task.sleep(for: .milliseconds(200))
        #expect(
            standIn.requests.filter { $0.showsWindow } == [.showPopover(moved)],
            "the second click, made before anything showed, meant open too: it opens once, under the item where it is now"
        )
    }

    @Test func aReadyFromAUIProcessAlreadyGoneIsIgnored() async throws {
        let standIn = try StandIn(firstSaysReadyAfterItExits: true)
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in })
        defer { ui.stop() }

        ui.send(.showSettings(tab: "general"))
        try await until { FileManager.default.fileExists(atPath: standIn.started.path) }
        ui.stop()
        try await until { ui.phase == .stopped }
        // Its child says ready 0.3 s after it exited.
        try await Task.sleep(for: .milliseconds(1000))
        #expect(ui.phase == .stopped, "a ready from a process already gone must not count")

        ui.send(.toggle(popover()))
        try await until { standIn.requests.contains(.showPopover(popover())) }
        #expect(
            standIn.requests.filter { $0.showsWindow } == [.showSettings(tab: "general"), .showPopover(popover())],
            "the next click starts a new UI process, which gets both")
    }

    @Test func aClickWhileItLaunchesKeepsTheListTheQueuedPopoverAskedFor() {
        let memoryToday = PopoverSelection(measure: .memory, today: true)
        let first = CGRect(x: 1090, y: 1329, width: 87, height: 22)
        let moved = CGRect(x: 40, y: 1329, width: 120, height: 22)
        var queue = UIQueue()
        queue.add(
            .showPopover(
                PopoverRequest(anchor: first, selection: memoryToday, requested: .distantPast)))
        queue.add(.toggle(PopoverRequest(anchor: moved, requested: .distantFuture)))
        #expect(
            queue.requests
                == [
                    .showPopover(
                        PopoverRequest(anchor: moved, selection: memoryToday, requested: .distantFuture))
                ],
            "a click brings the item's frame and time, not a list: `open-popover?measure=memory&list=today` still opens on it"
        )

        queue.add(.showPopover(PopoverRequest(anchor: first, requested: .distantPast)))
        #expect(
            queue.requests == [.showPopover(PopoverRequest(anchor: first, requested: .distantPast))],
            "a later request that names its options replaces them")
    }

    @Test func onlyTheUserMakesSorobandTheFrontApp() {
        let click = PopoverRequest(anchor: anchor, activates: true, requested: .distantPast)
        #expect(UIRequest.toggle(click).activates, "a click on the menu bar item")
        #expect(UIRequest.showOnboarding(activates: true).activates, "the Welcome window at the user's launch")
        // As the Debug URL commands send them (`DebugCommands`).
        let commands: [UIRequest] = [
            .showPopover(popover()), .showSettings(tab: "general"), .showHistory(arguments: [], replacing: true),
            .showOnboarding(),
        ]
        for command in commands {
            #expect(!command.activates, "\(command) comes from a Debug URL command, which must not take the keyboard")
        }
    }

    @Test func aClickWhileItLaunchesStillTakesTheKeyboardWithAQueuedCommand() {
        let click = PopoverRequest(anchor: anchor, activates: true, requested: .distantFuture)
        var commandFirst = UIQueue()
        commandFirst.add(.showPopover(popover()))
        commandFirst.add(.toggle(click))
        #expect(commandFirst.requests.map(\.activates) == [true], "the click joined the queued `open-popover`")

        var clickFirst = UIQueue()
        clickFirst.add(.toggle(click))
        clickFirst.add(.showPopover(popover()))
        #expect(clickFirst.requests.map(\.activates) == [true], "an `open-popover` after the click keeps the click's")
    }

    @Test func closingWithNoUIProcessStartsNone() {
        let ui = UIProcess(
            executableURL: URL(filePath: "/nonexistent/Soroband"), snapshot: { Self.snapshot }, handle: { _ in })
        for request: UIRequest in [.closePopover, .closeSettings, .closeHistory, .anchor(anchor), .dumpState] {
            ui.send(request)
            #expect(ui.phase == .stopped, "\(request) needs no UI process")
        }
    }

    @Test func aUIProcessThatDiedIsStartedAgainByTheNextClick() async throws {
        let standIn = try StandIn()
        var exits = 0
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in })
        ui.onExit = { exits += 1 }
        defer { ui.stop() }

        ui.send(.toggle(popover()))
        try await until { ui.phase == .ready }
        let first = try #require(ui.processIdentifier)
        kill(first, SIGKILL)
        try await until { ui.phase == .stopped }
        #expect(ui.phase == .stopped)
        #expect(exits == 1, "the menu bar process turns the popover's live polls off")

        ui.send(.toggle(popover(1)))
        try await until { ui.phase == .ready }
        let second = try #require(ui.processIdentifier)
        #expect(second != first)
    }

    @Test func aDebugStateAnswerReachesTheLatestRequestPastAnEarlierOnesTimeout() async throws {
        // Both requests go out in one step, the first with a short wait and the second with a long
        // one, and the answers come only after the first one's wait has run out, so a slow Mac
        // changes nothing.
        let standIn = try StandIn(stateAnswer: #"{"pid":1}"#)
        defer { standIn.releaseAnswers() }
        let ui = UIProcess(
            executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in },
            debugStateWait: .milliseconds(50))
        defer { ui.stop() }
        ui.send(.showSettings(tab: nil))
        try await until { ui.phase == .ready }

        var first: String?? = .none
        var second: String?? = .none
        ui.debugState { first = .some($0) }
        ui.debugStateWait = .seconds(60)
        ui.debugState { second = .some($0) }
        try await Task.sleep(for: .milliseconds(300))
        standIn.releaseAnswers()
        try await until { second != nil }
        #expect(first == .some(nil), "a newer request takes over from the first")
        #expect(second == .some(#"{"pid":1}"#), "the first request's timeout must not end the second's wait")
    }

    @Test func aWindowAskedOfAUIProcessThatStoppedReadingOpensInANewOne() async throws {
        let standIn = try StandIn(firstStopsReading: true)
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in })
        var exits = 0
        ui.onExit = { exits += 1 }
        defer { ui.stop() }

        ui.send(.showSettings(tab: "general"))
        let stalled = try #require(ui.processIdentifier)
        try await until { standIn.requests.contains(.showSettings(tab: "general")) }

        #expect(
            standIn.requests.contains(.showSettings(tab: "general")),
            "the request reached a UI process that reads, not a pipe nobody reads")
        #expect(ui.processIdentifier != stalled)
        #expect(exits >= 1, "the menu bar process turned the live polls off for the one it dropped")
    }

    @Test func theMenuBarProcessQuitsTheUIProcessWhenTheLingerRunsOut() async throws {
        // The stand-in shows Settings and closes it at once.
        let standIn = try StandIn(events: [.ready, .windows(open: true), .windows(open: false)])
        let ui = UIProcess(
            executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in },
            lingerDelay: .milliseconds(200))
        defer { ui.stop() }
        ui.send(.showSettings(tab: nil))
        let first = try #require(ui.processIdentifier)
        try await until { standIn.requests.contains(.quit) }
        #expect(standIn.requests.last == .quit)
        #expect(ui.phase == .stopped, "gone from the moment it was asked to quit")

        ui.send(.toggle(popover()))
        try await until { ui.phase == .ready }
        #expect(ui.processIdentifier != first, "a click after the linger starts a new UI process")
    }

    @Test func aClickWhileTheLingerCountsHoldsItUntilThePopoverCloses() async throws {
        let standIn = try StandIn(
            events: [.ready, .windows(open: true), .windows(open: false)],
            answers: ["toggle": .windows(open: true), "closePopover": .windows(open: false)])
        let ui = UIProcess(
            executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in },
            lingerDelay: .milliseconds(500))
        defer { ui.stop() }
        ui.send(.showSettings(tab: nil))
        try await until { ui.isLingering }
        try #require(ui.isLingering, "Settings closed, so the linger counts")

        ui.send(.toggle(popover()))
        try await Task.sleep(for: .seconds(1))
        #expect(!standIn.requests.contains(.quit), "the popover the click opened holds the linger")
        #expect(ui.phase == .ready)

        ui.send(.closePopover)
        try await until { standIn.requests.contains(.quit) }
        #expect(standIn.requests.last == .quit, "closing the popover lets the linger run again")
    }

    @Test func aWindowRequestThatOpensNothingLetsTheLingerRun() async throws {
        // The UI process answers a request that opened nothing (a click within 0.3 s of a close)
        // with no window open; a click made while it launched arrives as `showPopover`.
        let standIn = try StandIn(answers: ["showPopover": .windows(open: false)])
        let ui = UIProcess(
            executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in },
            lingerDelay: .milliseconds(300))
        defer { ui.stop() }
        ui.send(.toggle(popover()))
        try await until { standIn.requests.contains(.quit) }
        #expect(standIn.requests.last == .quit)
    }

    @Test func aUIProcessThatDiedMidCountdownLeavesItsReplacementAlone() async throws {
        // The first UI process dies as soon as its 3 s countdown runs; its replacement is kept
        // with `always`, so nothing may quit it when the first countdown would have run out.
        let standIn = try StandIn(answers: ["showPopover": .windows(open: false)])
        let ui = UIProcess(
            executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in },
            lingerDelay: .seconds(3))
        defer { ui.stop() }
        ui.send(.toggle(popover()))
        try await until { ui.phase == .ready && ui.isLingering }
        try #require(ui.phase == .ready && ui.isLingering, "no countdown ran, so the kill would cancel nothing")
        kill(try #require(ui.processIdentifier, "the countdown ran out before the kill"), SIGKILL)
        try await until { ui.phase == .stopped }

        ui.lingerDelay = nil
        ui.send(.toggle(popover(1)))
        try await until { ui.phase == .ready }
        try await Task.sleep(for: .milliseconds(3500))
        #expect(!standIn.requests.contains(.quit), "the dead process's countdown quit its replacement")
        #expect(ui.phase == .ready)
    }

    @Test func changesMadeInTheUIProcessReachTheMenuBarProcess() async throws {
        let changes: [UIEvent] = [
            .live(true), .setResetHour(4), .updateNetwork(id: 2, name: "Desk", kind: .ethernet),
            .setNetworkColor(id: 2, color: nil),
        ]
        let standIn = try StandIn(events: [.ready] + changes)
        var handled: [UIEvent] = []
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { handled.append($0) })
        defer { ui.stop() }

        ui.send(.showSettings(tab: nil))
        try await until { handled.count == changes.count }
        #expect(handled == changes)
    }

    @Test func aChangeTheMenuBarProcessDidNotMakeIsAnsweredWithItsState() async throws {
        // The UI process shows a new reset hour at once; the menu bar process failed to save it,
        // so nothing changed there, and the UI process must still hear the hour that holds.
        let standIn = try StandIn(events: [.ready, .setResetHour(4)])
        let ui = UIProcess(executableURL: standIn.script, snapshot: { Self.snapshot }, handle: { _ in })
        defer { ui.stop() }
        ui.send(.showSettings(tab: nil))
        let snapshots = { standIn.requests.filter { if case .snapshot = $0 { true } else { false } } }
        try await until { snapshots().count == 2 }
        #expect(snapshots() == [.snapshot(Self.snapshot), .snapshot(Self.snapshot)])
    }

    @Test func aSnapshotIsSentOnlyWhenItChanged() async throws {
        let standIn = try StandIn()
        var snapshot = Self.snapshot
        let ui = UIProcess(executableURL: standIn.script, snapshot: { snapshot }, handle: { _ in })
        defer { ui.stop() }
        ui.send(.showSettings(tab: nil))
        try await until { ui.phase == .ready }

        ui.publish()
        ui.publish()
        snapshot.resetHour = 4
        ui.publish()
        try await until { standIn.requests.contains(.snapshot(snapshot)) }
        let snapshots = standIn.requests.filter { if case .snapshot = $0 { true } else { false } }
        #expect(snapshots == [.snapshot(Self.snapshot), .snapshot(snapshot)])
    }
}

/// Decisions of the UI process that need no window.
@MainActor
struct UIHostTests {
    @Test func aClickOnTheItemTogglesThePopover() {
        let now = Date(timeIntervalSince1970: 1_793_000_000)
        var clicks = PopoverToggle()
        #expect(clicks.click(isShown: true, isClosing: false, now: now) == .close)
        #expect(clicks.click(isShown: false, isClosing: false, now: now) == .open)
    }

    /// What the real clicks showed: AppKit closes the popover on the item's mouse-down, about
    /// 40 ms before that click's toggle arrives.
    @Test func theClickAppKitClosedThePopoverOnIsIgnoredOnceAndTheNextOneOpensIt() {
        let close = Date(timeIntervalSince1970: 1_793_000_000)
        var clicks = PopoverToggle()
        clicks.closing(asked: false, at: close)
        #expect(
            clicks.click(isShown: false, isClosing: false, now: close.addingTimeInterval(0.04)) == .ignore,
            "the toggle of the click whose mouse-down closed it meant close")
        #expect(
            clicks.click(isShown: false, isClosing: false, now: close.addingTimeInterval(0.14)) == .open,
            "the next click, 0.1 s later, is a new one and opens it")

        clicks.closing(asked: false, at: close)
        #expect(
            clicks.click(isShown: true, isClosing: true, now: close.addingTimeInterval(0.04)) == .ignore,
            "also while AppKit still closes it")
        #expect(clicks.click(isShown: false, isClosing: false, now: close.addingTimeInterval(0.1)) == .open)

        clicks.closing(asked: false, at: close)
        #expect(
            clicks.click(isShown: false, isClosing: false, now: close.addingTimeInterval(1)) == .open,
            "a close with no click behind it (Escape, another app) ignores nothing a second later")
    }

    @Test func aClickRightAfterTheItemClosedThePopoverOpensItAgain() {
        // The toggle closed it, so the close was asked for and arms nothing.
        let close = Date(timeIntervalSince1970: 1_793_000_000)
        var clicks = PopoverToggle()
        clicks.closing(asked: true, at: close)
        #expect(
            clicks.click(isShown: true, isClosing: true, now: close.addingTimeInterval(0.05)) == .openAfterClose,
            "a click while the close is under way opens the popover once the close ends")
        #expect(
            clicks.click(isShown: false, isClosing: true, now: close.addingTimeInterval(0.05)) == .openAfterClose,
            "whether AppKit already reports the closing popover as hidden")
        #expect(
            clicks.click(isShown: false, isClosing: false, now: close.addingTimeInterval(0.1)) == .open,
            "a click once the close ended opens it at once")
    }

    @Test func closingThePopoverGivesTheKeyboardBackOnlyToTheAppTheClickTookItFrom() {
        #expect(
            KeyboardReturn.givesBack(
                hasPreviousApp: true, sorobandIsFront: true, popoverWasKey: true, clickInOtherWindow: false),
            "Escape or a click on the item: the app the user was in gets the keyboard back")
        #expect(
            !KeyboardReturn.givesBack(
                hasPreviousApp: false, sorobandIsFront: true, popoverWasKey: true, clickInOtherWindow: false),
            "Soroband was already in front when the popover opened: nothing to give back")
        #expect(
            !KeyboardReturn.givesBack(
                hasPreviousApp: true, sorobandIsFront: false, popoverWasKey: true, clickInOtherWindow: false),
            "the user clicked into another app, which keeps the keyboard")
        #expect(
            !KeyboardReturn.givesBack(
                hasPreviousApp: true, sorobandIsFront: true, popoverWasKey: false, clickInOtherWindow: false),
            "Settings or History reached through the popover's buttons or ⌘, is key first and keeps the keyboard")
        #expect(
            !KeyboardReturn.givesBack(
                hasPreviousApp: true, sorobandIsFront: true, popoverWasKey: true, clickInOtherWindow: true),
            "a click into a Settings or History window behind the popover closes it before that window is key, and keeps it"
        )
        // A Settings window left open in the background is not key as the popover closes: the
        // first case holds.
    }

    @Test func onlyAFreshMouseDownInAnotherWindowCountsAsAClickIntoIt() {
        #expect(
            KeyboardReturn.isClickInOtherWindow(type: .leftMouseDown, inOtherWindow: true, age: 0.01),
            "a click into Settings behind the popover began this close")
        #expect(
            !KeyboardReturn.isClickInOtherWindow(type: .leftMouseDown, inOtherWindow: true, age: 5),
            "a stale click in Settings: the item's toggle or the outside-click monitor began this close")
        #expect(
            !KeyboardReturn.isClickInOtherWindow(type: .keyDown, inOtherWindow: true, age: 0.01),
            "a key in another window is no click into it")
        #expect(
            !KeyboardReturn.isClickInOtherWindow(type: .leftMouseDown, inOtherWindow: false, age: 0.01),
            "a click in the popover itself")
    }

    @Test func aMouseDownOnTheItemLeavesTheCloseToItsToggle() {
        let item = CGRect(x: 1180, y: 1095, width: 60, height: 22)
        #expect(
            !PopoverController.closesOnMouseDown(at: CGPoint(x: 1200, y: 1105), inOwnWindow: false, item: item),
            "a press held on the item must not close here and reopen on release")
        #expect(
            PopoverController.closesOnMouseDown(at: CGPoint(x: 900, y: 1105), inOwnWindow: false, item: item),
            "empty menu bar")
        #expect(
            PopoverController.closesOnMouseDown(at: CGPoint(x: 400, y: 300), inOwnWindow: false, item: item),
            "another app")
        #expect(PopoverController.closesOnMouseDown(at: CGPoint(x: 1200, y: 1105), inOwnWindow: false, item: nil))
    }

    @Test func aClickInThePopoverKeepsItOpen() {
        // As macOS 27.3 delivered it: the location is inside the popover's window, not on screen.
        #expect(
            !PopoverController.closesOnMouseDown(
                at: CGPoint(x: 183, y: 417), inOwnWindow: true, item: CGRect(x: 515, y: 1298, width: 101, height: 22)))
    }

    /// Waits for `condition` up to 3 s: the main actor can be busy with other tests' rendering.
    private func until(_ condition: () -> Bool) async throws {
        for _ in 0..<300 where !condition() {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test func everyRequestForAWindowIsAnsweredWithTheWindowsOpen() {
        let popover = PopoverRequest(anchor: .zero, requested: .distantPast)
        #expect(
            UIHost.windowsReport(open: false, reported: false, after: .toggle(popover)) == .windows(open: false),
            "a click ignored within 0.3 s of a close opened nothing, and must say so")
        #expect(
            UIHost.windowsReport(
                open: false, reported: false, after: .showHistory(arguments: ["--range"], replacing: false))
                == .windows(open: false),
            "History options it cannot read open nothing either")
        #expect(UIHost.windowsReport(open: true, reported: false, after: nil) == .windows(open: true))
        #expect(
            UIHost.windowsReport(open: true, reported: true, after: nil) == nil, "no change, no request: nothing to say"
        )
        #expect(UIHost.windowsReport(open: false, reported: false, after: .closePopover) == nil)
    }

    @Test func sorobandIsInTheDockOnlyWhileAWindowOtherThanThePopoverIsOpen() {
        // Settings or History open: a Dock icon and ⌘-Tab bring it back from behind other windows.
        #expect(UIHost.activationPolicy(current: .accessory, windowOpen: true) == .regular)
        // The last one closed, or only the popover open: a menu bar app again.
        #expect(UIHost.activationPolicy(current: .regular, windowOpen: false) == .accessory)
        #expect(UIHost.activationPolicy(current: .accessory, windowOpen: false) == nil)
        #expect(UIHost.activationPolicy(current: .regular, windowOpen: true) == nil)
        #expect(
            UIHost.activationPolicy(current: .prohibited, windowOpen: false) == nil,
            "a UI process that has shown nothing yet never takes activation")
    }

    @Test func quitFromTheDockQuitsSorobandButLogOutIsNeverRefused() {
        #expect(
            UIHost.quitReply(askedByMenuBar: false, hasQuitReason: false) == .askMenuBar,
            "Dock Quit or ⌘Q: the menu bar process quits Soroband, not only the windows")
        #expect(UIHost.quitReply(askedByMenuBar: true, hasQuitReason: false) == .quit, "the linger ran out")
        #expect(
            UIHost.quitReply(askedByMenuBar: false, hasQuitReason: true) == .quit,
            "log out, restart and shut down are never cancelled")
    }

    @Test func aWindowCaptureGoesToTheProcessThatHasTheWindow() {
        #expect(DebugCommands.captureTarget(number: 7, here: [3, 7], uiProcessRuns: true) == .here)
        #expect(DebugCommands.captureTarget(number: 9, here: [3, 7], uiProcessRuns: true) == .uiProcess)
        #expect(
            DebugCommands.captureTarget(number: 9, here: [3, 7], uiProcessRuns: false) == .none,
            "with no UI process the miss is logged here, not sent to a process that does not exist")
    }

    @Test func anExportRequestDropsTheLastCSVFirst() throws {
        let file = FileManager.default.temporaryDirectory.appending(path: "history-\(UUID()).csv")
        try Data("stale".utf8).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        var existedWhenAsked: Bool?
        DebugCommands.requestHistoryExport(to: file) {
            existedWhenAsked = FileManager.default.fileExists(atPath: file.path)
        }
        #expect(existedWhenAsked == false, "an export that writes nothing leaves no file to read as this one")
    }

    @Test func itQuitsOnlyAfterTheLingerWithNoWindowOpen() async throws {
        var quits = 0
        let linger = Linger(delay: .seconds(1)) { quits += 1 }
        linger.windowsOpen = true
        try await Task.sleep(for: .milliseconds(1500))
        #expect(quits == 0, "a window is open")

        linger.windowsOpen = false
        #expect(linger.isCounting)
        try await Task.sleep(for: .milliseconds(100))
        linger.windowsOpen = true
        try await Task.sleep(for: .milliseconds(1500))
        #expect(quits == 0, "a window opened again before the linger ran out")

        linger.windowsOpen = false
        try await Task.sleep(for: .milliseconds(100))
        #expect(quits == 0, "closing it starts the full linger again")
        try await until { quits == 1 }
        #expect(quits == 1)
    }

    @Test func withNoDelayItNeverQuitsUntilADelayIsSet() async throws {
        let clock = ContinuousClock()
        var quits = 0
        var quitAt: ContinuousClock.Instant?
        let linger = Linger(delay: nil) {
            quits += 1
            quitAt = clock.now
        }
        #expect(!linger.isCounting, "always: no window open, and nothing counts down")
        try await Task.sleep(for: .milliseconds(200))
        #expect(quits == 0)

        linger.delay = .seconds(1)
        #expect(linger.isCounting, "a delay set while no window is open starts the countdown")
        linger.delay = nil
        #expect(!linger.isCounting, "always again stops it")
        try await Task.sleep(for: .milliseconds(1500))
        #expect(quits == 0)

        // Every settings reread assigns the delay again (`Usage.reloadSettings`); the same value
        // keeps the countdown where it is.
        // Set again 1 s into 2 s: the quit comes at 2 s, a restarted countdown's at 3 s at the
        // earliest, however late this test's own sleeps wake.
        let set = clock.now
        linger.delay = .seconds(2)
        try await Task.sleep(for: .seconds(1))
        try #require(quits == 0, "the sleep ran past the deadline, so this step would prove nothing")
        linger.delay = .seconds(2)
        try await until { quits == 1 }
        let quit = try #require(quitAt, "the countdown never ran out")
        #expect(quit - set < .seconds(3), "setting the same delay again restarted the countdown")
    }

    @Test func aUIProcessWhoseFirstWindowNeverOpenedQuitsToo() async throws {
        var quits = 0
        _ = Linger(delay: .milliseconds(50)) { quits += 1 }
        try await until { quits == 1 }
        #expect(quits == 1)
    }

    @Test func theUIProcessShowsWhatTheMenuBarProcessHolds() throws {
        let snapshot = UISnapshot(
            status: EngineStatus(
                networkID: 2, todayStart: Date(timeIntervalSince1970: 1_793_000_000), resetHour: 4,
                todayNetworkInterfaces: ByteCounts(rx: 12, tx: 3), speed: ByteCounts(rx: 1, tx: 2), check: .degraded),
            registry: [
                RegisteredNetwork(id: 2, key: "wifi:Home", name: "Home", kind: .wifi, lastUsed: 1_793_000_000, color: 3)
            ],
            menuBarLayout: MenuBarLayout(
                scope: .all, readings: [.download, .speedUp], style: .labeled),
            warnings: [Warning(kind: .disk, since: 7, app: nil, free: 9, notify: true)],
            resetHour: 4,
            current: Network(id: 2, key: "wifi:Home", name: "Home", kind: .wifi),
            connectedSince: Date(timeIntervalSince1970: 1_792_990_000),
            // An accent only: an appearance would change the test host's own.
            theme: Theme(accent: .plum))
        let line = try JSONEncoder().encode(UIRequest.snapshot(snapshot))
        #expect(try JSONDecoder().decode(UIRequest.self, from: line) == .snapshot(snapshot), "every field crosses")

        let usage = Usage()
        usage.mirror(snapshot)
        #expect(usage.status == snapshot.status)
        #expect(usage.registry == snapshot.registry)
        #expect(usage.menuBarLayout == snapshot.menuBarLayout)
        #expect(usage.warnings == snapshot.warnings)
        #expect(usage.resetHour == 4)
        #expect(usage.theme == Theme(accent: .plum))
    }

    /// The snapshot the menu bar process sends carries the theme it read, so `soroband config set
    /// accent` reaches the windows. The test host's settings are shared, so the value is put back.
    @Test func theSnapshotSentCarriesTheTheme() throws {
        let original = try #require(Core.setting(Accent.settingKey))
        defer {
            Core.setSetting(Accent.settingKey, to: original)
            Usage.shared.reloadSettings()
        }
        let picked: Accent = original == Accent.teal.rawValue ? .rose : .teal
        #expect(Core.setSetting(Accent.settingKey, to: picked.rawValue))
        Usage.shared.reloadSettings()
        #expect(UISnapshot.current().theme.accent == picked)
    }
}
