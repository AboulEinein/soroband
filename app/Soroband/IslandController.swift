import AppKit

/// The island, in the menu bar process: a transparent panel over the notch, which opens the
/// peek while the pointer rests on it.
///
/// With the island off, or no display with a notch, no panel exists. Closed, it does no work: the
/// pointer and one timer wake it, and a poll refreshes its numbers only while it is open.
@MainActor
final class IslandController {
    static let shared = IslandController()

    private(set) var settings = IslandSettings()
    private var state = PeekState()
    private var panel: IslandPanel?
    private var timer: Task<Void, Never>?
    private var started = false
    /// What the open peek shows, so a poll redraws only what changed.
    private var shown: PeekContent?

    func start() {
        guard !started else { return }
        started = true
        reloadSettings()
        NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { _ in
            MainActor.assumeIsolated { IslandController.shared.makePanel() }
        }
    }

    /// Rereads the island's settings, after `soroband config set` or a change in Settings.
    func reloadSettings() {
        guard started else { return }
        let old = settings
        settings = IslandSettings(value: Core.setting)
        guard settings != old else { return }
        UIProcess.shared.publish()
        makePanel()
    }

    /// After each poll: the open peek follows the numbers.
    func polled() {
        guard shown != nil, let content = content(), content != shown else { return }
        panel?.island.replace(with: PeekView.view(content))
        shown = content
    }

    private func content() -> PeekContent? {
        PeekContent.make(
            settings: Usage.shared.resources, gauges: Usage.shared.gauges, top: Core.resources?.top)
    }

    private func makePanel() {
        panel?.close()
        panel = nil
        // A new panel's view starts with no pointer on it.
        state = PeekState()
        shown = nil
        timer?.cancel()
        guard settings.enabled, let screen = NSScreen.screens.first(where: { IslandGeometry(screen: $0) != nil }),
            let geometry = IslandGeometry(screen: screen)
        else { return }
        let panel = IslandPanel(screen: screen, geometry: geometry)
        panel.island.onHover = { IslandController.shared.hover($0) }
        panel.island.onClick = { IslandController.shared.clicked() }
        self.panel = panel
    }

    // MARK: Opening and closing

    private var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    private func hover(_ inside: Bool) {
        state.hover(inside, now: now)
        schedule()
    }

    private func clicked() {
        state.click()
        schedule()
        render()
    }

    /// One timer, to the next opening or closing.
    private func schedule() {
        timer?.cancel()
        guard let at = state.nextChange else { return }
        let delay = max(0, at - now)
        timer = Task { [weak self] in
            try? await Task.sleep(for: .seconds(delay))
            guard !Task.isCancelled, let self else { return }
            self.state.advance(now: max(self.now, at))
            self.render()
        }
    }

    private func render() {
        guard let island = panel?.island else { return }
        if state.isOpen, shown == nil, let content = content(), !isFullScreen(on: panel?.screen) {
            shown = content
            island.show(.peek(island.geometry, style: settings.style), view: PeekView.view(content))
        } else if !state.isOpen, shown != nil {
            shown = nil
            island.show(.rest(island.geometry), view: nil)
        }
    }

    // MARK: Full screen

    /// Whether the app in front has a window covering the whole of `screen`, as a full-screen
    /// app's does: the peek stays closed over it.
    private func isFullScreen(on screen: NSScreen?) -> Bool {
        guard let screen, let front = NSWorkspace.shared.frontmostApplication else { return false }
        let windows =
            CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
            as? [[String: Any]] ?? []
        return Self.coversDisplay(
            windows: windows, owner: front.processIdentifier, display: screen.frame,
            mainDisplayHeight: NSScreen.screens.first?.frame.maxY ?? 0)
    }

    /// Whether one of `owner`'s windows in `windows` (as `CGWindowListCopyWindowInfo` describes
    /// them: bounds from the main display's top left) lies exactly over `display` (a frame from
    /// its bottom left, as `NSScreen` gives it), at the normal window level.
    nonisolated static func coversDisplay(
        windows: [[String: Any]], owner: pid_t, display: CGRect, mainDisplayHeight: CGFloat
    ) -> Bool {
        windows.contains { window in
            guard (window[kCGWindowOwnerPID as String] as? pid_t) == owner,
                (window[kCGWindowLayer as String] as? Int) == 0,
                let bounds = window[kCGWindowBounds as String] as? NSDictionary,
                let rect = CGRect(dictionaryRepresentation: bounds)
            else { return false }
            let frame = CGRect(
                x: rect.minX, y: mainDisplayHeight - rect.maxY, width: rect.width, height: rect.height)
            return frame == display
        }
    }

    // MARK: Debug

    #if DEBUG
    struct DebugState: Encodable {
        let enabled: Bool
        let style: String
        /// `rest` or `peek`.
        let showing: String
        /// The open peek's columns as they read: "Memory used 21.4 GB, Docker 9.1 GB".
        let readings: [String]
        /// The island's panel's window number; its frame is in `windows`.
        let panel: Int?
    }

    /// What the island shows, for `soroband debug state`.
    var debugState: DebugState {
        DebugState(
            enabled: settings.enabled, style: settings.style.rawValue, showing: shown == nil ? "rest" : "peek",
            readings: shown?.readings.map { reading in
                let detail: String =
                    switch reading.detail {
                    case .app(_, let name, let value): ", \(name) \(value)"
                    case .text(let text): " \(text)"
                    case nil: ""
                    }
                return "\(reading.gauge.title) \(reading.gauge.value)" + detail
            } ?? [],
            panel: panel?.windowNumber)
    }

    /// `soroband-debug://hover-island`: the pointer at `point` on the island (in its
    /// view's coordinates), or off it with nil.
    func debugHover(at point: CGPoint?) {
        panel?.island.pointer(at: point)
    }

    /// The island view, for captures and the hover command's coordinates.
    var debugIsland: IslandView? { panel?.island }
    #endif
}

/// A transparent, borderless, non-activating panel over the top of a display, holding the island.
/// Its transparent pixels pass clicks through, so it can lie over the menu bar; it never takes
/// the keyboard.
@MainActor
final class IslandPanel: NSPanel {
    let island: IslandView

    init(screen: NSScreen, geometry: IslandGeometry) {
        let size = CGSize(width: IslandMetrics.panelWidth, height: geometry.menuBarHeight + IslandMetrics.panelDepth)
        let frame = CGRect(
            x: screen.frame.midX - size.width / 2, y: screen.frame.maxY - size.height, width: size.width,
            height: size.height)
        island = IslandView(frame: CGRect(origin: .zero, size: size), geometry: geometry)
        super.init(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        isOpaque = false
        backgroundColor = .clear
        hasShadow = false
        level = .statusBar
        isReleasedWhenClosed = false
        becomesKeyOnlyIfNeeded = true
        collectionBehavior = [.canJoinAllSpaces, .stationary, .fullScreenAuxiliary, .ignoresCycle]
        contentView = island
        orderFrontRegardless()
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}
