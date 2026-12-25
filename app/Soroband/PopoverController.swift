import AppKit
import SwiftUI

/// The popover, in the UI process, under the menu bar item the menu bar process draws.
///
/// An `NSPopover` points at a view; the item lives in another process, so the popover points at a
/// transparent panel laid over the item, which lets every click through. The popover's view is
/// created when it opens and released when it closes, so nothing of it redraws while it is closed.
@MainActor
final class PopoverController: NSObject, NSPopoverDelegate {
    static let shared = PopoverController()

    private let popover = NSPopover()
    private var anchor: NSPanel?
    /// What a click on the item does, after the closes so far.
    private var clicks = PopoverToggle()
    /// Whether the close under way is one this controller asked for (`closePopover()`).
    private var closeAsked = false
    /// Between `popoverWillClose` and `popoverDidClose`, while the close animates.
    private var isClosing = false
    /// A click that arrived while the popover closed, shown once the close ends.
    private var openAfterClose: PopoverRequest?
    /// History draws once offscreen after the first popover, so History… opens without the first
    /// layout of SwiftUI and Charts in this process.
    private var warmedHistory = false
    /// From the click in the menu bar process to the popover's window on screen, as WindowServer
    /// reports it (its occlusion state turning visible), for `soroband debug state`.
    private(set) var openDuration: TimeInterval?
    private var occlusion: NSObjectProtocol?
    /// The app that had the keyboard before a click brought the popover forward; it gets it back
    /// when the popover closes.
    private var previousApp: NSRunningApplication?
    /// Whether the popover was the key window as its close began, and whether a mouse-down in
    /// another of this app's windows began it (`KeyboardReturn`).
    private var wasKeyAtClose = false
    private var clickInOtherWindowAtClose = false
    /// Closes the popover on a click in another app or on the menu bar, which a transient popover
    /// misses; installed only while it is shown.
    private var outsideClicks: Any?

    var isShown: Bool { popover.isShown }

    /// The theme's light or dark (`Theme.apply`), or nil for macOS's. Set on the popover itself,
    /// which does not take the app's appearance: its frame would stay macOS's around content in
    /// the theme's.
    var appearance: NSAppearance? {
        get { popover.appearance }
        set { popover.appearance = newValue }
    }

    override init() {
        super.init()
        popover.behavior = .transient
        // Animated, the popover counts as shown for about 0.5 s after it leaves the screen, and a
        // click on the item meanwhile cannot open it again.
        popover.animates = false
        popover.delegate = self
    }

    func toggle(_ request: PopoverRequest) {
        switch clicks.click(isShown: popover.isShown, isClosing: isClosing, now: .now) {
        case .close: closePopover()
        case .open: show(request)
        case .openAfterClose: openAfterClose = request
        case .ignore: break
        }
    }

    /// Every close this controller makes goes through here, so `popoverWillClose` can tell it
    /// from one AppKit makes by itself.
    private func closePopover() {
        guard popover.isShown, !isClosing else { return }
        closeAsked = true
        popover.performClose(nil)
    }

    /// Opens the popover on the request's list.
    func show(_ request: PopoverRequest) {
        guard !popover.isShown else { return }
        Usage.shared.isLive = true
        popover.contentViewController = makeContent(request.selection)
        presentBuilt(request)
    }

    private func makeContent(_ selection: PopoverSelection) -> NSViewController {
        NSHostingController(
            rootView: LivePopover(
                selection: selection,
                openHistory: { [weak self] measure in
                    // A History already open turns to the resource's page, as a new one opens on it.
                    HistoryWindow.shared.model?.select(range: .day, anchor: .now, measure: measure)
                    HistoryWindow.shared.show(
                        HistoryOptions(
                            range: .day, measure: measure, current: NetworkMonitor.shared.current?.id,
                            requested: .now), activates: true)
                    self?.closePopover()
                },
                openNetwork: { [weak self] in
                    let current = NetworkMonitor.shared.current?.id
                    HistoryWindow.shared.model?.select(
                        range: .month, anchor: .now, network: .some(current), measure: .some(nil))
                    HistoryWindow.shared.show(
                        HistoryOptions(range: .month, network: current, current: current, requested: .now),
                        activates: true)
                    self?.closePopover()
                },
                openSettings: { [weak self] in
                    // Settings first, so it is key as the popover's close begins and keeps the keyboard.
                    SettingsWindow.shared.show(activates: true)
                    self?.closePopover()
                },
                quit: { UIHost.send(.quit) }
            ).themed())
    }

    private func presentBuilt(_ request: PopoverRequest) {
        let view = anchorView(at: request.anchor)
        // The popover takes keys and clicks only once the app is active.
        if request.activates {
            let front = NSWorkspace.shared.frontmostApplication
            // Soroband in front keeps the app a popover reopened during its close took it from.
            if front != .current { previousApp = front }
            // A click on the item in the menu bar's overflow reaches the menu bar process while it
            // is not active, so its yield gives nothing and `NSApp.activate()` is refused; this
            // call, deprecated but still honored, brings Soroband forward from the overflow too.
            NSApp.activate(ignoringOtherApps: true)
        }
        popover.show(relativeTo: view.bounds, of: view, preferredEdge: .minY)
        let window = popover.contentViewController?.view.window
        if request.activates { window?.makeKey() }
        if let window { timeUntilOnScreen(window, from: request.requested) }
        if let outsideClicks { NSEvent.removeMonitor(outsideClicks) }
        outsideClicks = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]
        ) { [weak self] event in
            // An event for another app's window has no window here, so its location is on screen,
            // as the item's frame is; `NSEvent.mouseLocation` would be wherever the pointer is now.
            let location = event.locationInWindow
            let inOwnWindow = event.window != nil
            MainActor.assumeIsolated {
                guard let self,
                    Self.closesOnMouseDown(at: location, inOwnWindow: inOwnWindow, item: self.anchor?.frame)
                else { return }
                self.closePopover()
            }
        }
        UIHost.send(.popover(shown: true))
        UIHost.windowsChanged()
    }

    func close() {
        openAfterClose = nil
        closePopover()
    }

    private func timeUntilOnScreen(_ window: NSWindow, from requested: Date) {
        if let occlusion { NotificationCenter.default.removeObserver(occlusion) }
        occlusion = NotificationCenter.default.addObserver(
            forName: NSWindow.didChangeOcclusionStateNotification, object: window, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, window.occlusionState.contains(.visible) else { return }
                self.openDuration = Date.now.timeIntervalSince(requested)
                if let occlusion = self.occlusion { NotificationCenter.default.removeObserver(occlusion) }
                self.occlusion = nil
            }
        }
    }

    /// Follows the menu bar item when it moves or changes width.
    func move(to rect: CGRect) {
        guard popover.isShown, let anchor, anchor.frame != rect, let view = anchor.contentView else { return }
        anchor.setFrame(rect, display: false)
        popover.positioningRect = view.bounds
    }

    private func anchorView(at rect: CGRect) -> NSView {
        let window =
            anchor
            ?? {
                // A non-activating panel, as a status item's window is: AppKit then lets the popover
                // become key and draw as active without this app in front, as a status item's
                // popover does. A plain window leaves it drawn inactive (its default button gray).
                let window = NSPanel(
                    contentRect: rect, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
                window.isOpaque = false
                window.backgroundColor = .clear
                window.hasShadow = false
                window.ignoresMouseEvents = true
                window.isReleasedWhenClosed = false
                window.level = .statusBar
                window.collectionBehavior = [.canJoinAllSpaces, .stationary, .fullScreenAuxiliary, .ignoresCycle]
                return window
            }()
        anchor = window
        window.setFrame(rect, display: false)
        window.orderFrontRegardless()
        return window.contentView!
    }

    /// Whether a mouse-down the global monitor saw closes the popover: anywhere but in this
    /// process's windows, the popover among them, whose clicks macOS 27.3 can hand a global monitor
    /// too, and on the menu bar item, whose click reaches the toggle on its mouse-up. AppKit itself
    /// closes the transient popover on the item's mouse-down; `PopoverToggle` then ignores that
    /// click's toggle.
    nonisolated static func closesOnMouseDown(at point: CGPoint, inOwnWindow: Bool, item: CGRect?) -> Bool {
        !inOwnWindow && !(item?.contains(point) ?? false)
    }

    /// Set as the close starts, not after its animation, which can end after the click's toggle.
    func popoverWillClose(_ notification: Notification) {
        clicks.closing(asked: closeAsked, at: .now)
        closeAsked = false
        isClosing = true
        let window = popover.contentViewController?.view.window
        wasKeyAtClose = window?.isKeyWindow == true
        let event = NSApp.currentEvent
        clickInOtherWindowAtClose = KeyboardReturn.isClickInOtherWindow(
            type: event?.type, inOtherWindow: event?.window != nil && event?.window !== window,
            age: ProcessInfo.processInfo.systemUptime - (event?.timestamp ?? 0))
    }

    func popoverDidShow(_ notification: Notification) {
        guard !warmedHistory else { return }
        warmedHistory = true
        HistoryWindow.shared.warmUp()
    }

    /// Gives the keyboard back to the app that had it when the popover opened, when
    /// `KeyboardReturn` says so.
    private func returnKeyboard() {
        defer { previousApp = nil }
        guard
            KeyboardReturn.givesBack(
                hasPreviousApp: previousApp != nil,
                sorobandIsFront: NSWorkspace.shared.frontmostApplication == .current, popoverWasKey: wasKeyAtClose,
                clickInOtherWindow: clickInOtherWindowAtClose)
        else { return }
        previousApp?.activate()
    }

    func popoverDidClose(_ notification: Notification) {
        isClosing = false
        let reopen = openAfterClose
        openAfterClose = nil
        if let outsideClicks { NSEvent.removeMonitor(outsideClicks) }
        outsideClicks = nil
        // A popover opening again keeps the keyboard, and the app to give it back to later.
        if reopen == nil { returnKeyboard() }
        popover.contentViewController = nil
        anchor?.orderOut(nil)
        AppIcons.clear()
        Usage.shared.isLive = false
        UIHost.send(.popover(shown: false))
        UIHost.windowsChanged()
        if let reopen { show(reopen) }
    }
}

/// The popover's content, following `Usage` while it is open.
private struct LivePopover: View {
    var usage = Usage.shared
    var monitor = NetworkMonitor.shared
    var location = LocationAccess.shared
    @State var selection: PopoverSelection
    /// The last resource read with rates in it, or the first one, which has only footprints.
    @State private var reading: ResourceNow?
    /// Today's resources per app, read when Today shows and again each minute, as the engine
    /// writes them.
    @State private var today: ResourceHistoryData?
    /// The last hour's gauges, read again each minute.
    @State private var minutes: MinuteRecord?
    @State private var disk: DiskSpace?
    @State private var canReadAll = false
    @State private var diskFailed = false
    /// Opens History on today's page of a resource; on the data page when nil.
    let openHistory: (ResourceMeasure?) -> Void
    let openNetwork: () -> Void
    let openSettings: () -> Void
    let quit: () -> Void

    var body: some View {
        let resources = PopoverResources.make(
            settings: usage.resources, gauges: usage.gauges, selection: selection, reading: reading, today: today,
            minutes: minutes, disk: disk, warnings: usage.warnings, canReadAll: canReadAll, diskFailed: diskFailed)
        let list = resources.gauges.isEmpty ? nil : resources.selection.list
        let minute = Int(Date.now.timeIntervalSince1970 / 60)
        PopoverView(
            content: PopoverContent.make(
                status: usage.status, registry: usage.registry, current: monitor.current,
                locationAllowed: location.isAllowed),
            resources: resources, selection: $selection,
            measureDisk: { DiskMeasuring.start(mayWalk: true) },
            openFullDiskAccess: { NSWorkspace.shared.open(DiskMeasuring.fullDiskAccessSettings) },
            openHistory: { openHistory(resources.gauges.isEmpty ? nil : resources.selection.measure) },
            openNetwork: openNetwork,
            allowLocation: { location.allow() },
            openSettings: openSettings, quit: quit
        )
        .onChange(of: monitor.current) { usage.reloadRegistry() }
        .task(id: list == .now) {
            if list == .now { await followNow() }
        }
        .task(id: list == .space) {
            if list == .space { await followDisk() }
        }
        .task(id: list == .today ? TodayKey(measure: resources.selection.measure, minute: minute) : nil) {
            if list == .today { await readToday(resources.selection.measure) }
        }
        .task(id: minute) {
            guard list != nil else { return }
            let volume = usage.resources.diskVolume
            let answer = await BlockingWork.run {
                Core.resourceMinutes(from: .now.addingTimeInterval(-3600), to: .now, volume: volume)
            }
            if !Task.isCancelled { minutes = answer }
        }
        .onAppear {
            // macOS may reveal the Wi‑Fi name later than `refreshUntilNamed` looked for it.
            if location.isAllowed, monitor.current?.key.hasPrefix("wifi-router:") == true { monitor.refresh() }
        }
    }

    /// Reads what each app uses every 2 seconds, in this process, until the list goes.
    private func followNow() async {
        while !Task.isCancelled {
            let read = await BlockingWork.run { Core.now() }
            if Task.isCancelled { break }
            // A first read after the list came back keeps the rates on screen until the next.
            if let read, read.seconds > 0 || reading == nil { reading = read }
            try? await Task.sleep(for: .seconds(read?.seconds == 0 ? 1 : 2))
        }
        await BlockingWork.run { Core.stopNow() }
    }

    private func readToday(_ measure: ResourceMeasure) async {
        guard usage.status.state != .starting else { return }
        let start = usage.status.todayStart
        // Spans are whole hours: the day from today's start takes in the hour under way. A local
        // day has 23 or 25 hours when the clocks change.
        let end = Calendar.current.date(byAdding: .day, value: 1, to: start) ?? start.addingTimeInterval(86_400)
        let query = ResourceQuery(
            interval: DateInterval(start: start, end: end), previous: nil, step: .hour, measure: measure)
        let answer = await BlockingWork.run { Core.resourceHistory(query) }
        // A newer read took this one's place while it ran: its answer is stale.
        if !Task.isCancelled { today = answer }
    }

    /// Shows the disk as last measured, has it measured again when it is due, and follows a
    /// measuring under way until the list goes.
    private func followDisk() async {
        var wasRunning = true
        var asked = false
        while !Task.isCancelled {
            canReadAll = Core.hasFullDiskAccess
            var isRunning = DiskMeasuring.isRunning
            diskFailed = DiskMeasuring.hasFailed
            // Read once more after it ended, for what it wrote last.
            if isRunning || wasRunning || disk?.measuring == true {
                let answer = await BlockingWork.run { Core.diskSpace() }
                if Task.isCancelled { return }
                if let answer { disk = answer }
                let mayWalk = DiskMeasuring.isOnCharger
                if !asked, let answer, DiskMeasuring.isDue(answer, canReadAll: canReadAll, mayWalk: mayWalk) {
                    asked = true
                    DiskMeasuring.start(mayWalk: mayWalk)
                    // A refresh can end before the next look.
                    isRunning = true
                }
            }
            wasRunning = isRunning
            try? await Task.sleep(for: .seconds(2))
        }
    }
}

/// What today's list depends on.
private struct TodayKey: Equatable {
    var measure: ResourceMeasure
    /// The engine writes its resources once a minute.
    var minute: Int
}
