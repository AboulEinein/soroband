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
        let grows = (content.problem == nil) != (shown?.problem == nil)
        shown = content
        if grows {
            open(content)
        } else {
            panel?.island.replace(with: PeekView.view(content))
        }
    }

    private func content() -> PeekContent? {
        PeekContent.make(
            settings: Usage.shared.resources, gauges: Usage.shared.gauges, top: Core.resources?.top,
            warnings: Warnings.shared.current)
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
        if state.isOpen, shown == nil, let content = content() {
            shown = content
            open(content)
        } else if !state.isOpen, shown != nil {
            shown = nil
            island.show(.rest(island.geometry), view: nil)
        }
    }

    private func open(_ content: PeekContent) {
        guard let island = panel?.island else { return }
        island.show(
            .peek(island.geometry, style: settings.style, hasProblem: content.problem != nil),
            view: PeekView.view(content))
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
        /// The open peek's line about a problem.
        let problem: String?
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
            problem: shown?.problem, panel: panel?.windowNumber)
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
