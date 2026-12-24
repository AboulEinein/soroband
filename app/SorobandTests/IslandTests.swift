import AppKit
import Foundation
import Testing

@testable import Soroband

/// When the peek opens and closes.
struct PeekStateTests {
    @Test func aPointerPassingOverTheNotchOpensNothing() {
        var state = PeekState()
        state.hover(true, now: 0)
        state.advance(now: 0.3)
        #expect(!state.isOpen, "not rested long enough")
        state.hover(false, now: 0.3)
        #expect(state.nextChange == nil)
        state.advance(now: 5)
        #expect(!state.isOpen)
    }

    @Test func thePeekOpensOnceThePointerRestedAndClosesAfterItLeft() {
        var state = PeekState()
        state.hover(true, now: 0)
        #expect(state.nextChange == 0.4)
        state.advance(now: 0.4)
        #expect(state.isOpen && state.nextChange == nil, "it stays open while the pointer is on it")
        state.hover(false, now: 10)
        state.advance(now: 10.3)
        #expect(state.isOpen)
        // Back before it closed: it stays.
        state.hover(true, now: 10.3)
        state.advance(now: 60)
        #expect(state.isOpen)
        state.hover(false, now: 60)
        state.advance(now: 60.4)
        #expect(!state.isOpen)
    }

    @Test func aClickClosesThePeekUntilThePointerComesBack() {
        var state = PeekState()
        state.hover(true, now: 0)
        state.advance(now: 0.4)
        state.click()
        #expect(!state.isOpen && state.nextChange == nil, "the pointer still on the notch opens nothing")
        state.hover(false, now: 2)
        state.hover(true, now: 3)
        state.advance(now: 3.4)
        #expect(state.isOpen)
    }

}

/// What the peek shows: the gauges as Settings › Resources says they read, and what uses the most.
struct PeekContentTests {
    let gauges = Gauges(
        on: true, cpuBusy: 0.23, memoryUsed: 20 << 30, memoryLevel: 60, pressure: 1, volumeFree: 210_000_000_000,
        volumeSize: 1_000_000_000_000, memoryTotal: 32 << 30)
    let xcode = Core.TopApps.App(id: "/Applications/Xcode.app", name: "Xcode", value: 1.5)
    let docker = Core.TopApps.App(id: "/Applications/Docker.app", name: "Docker", value: 9 * 1_073_741_824)

    @Test func cpuAndMemoryNameTheirTopAppAndDiskItsSize() throws {
        let content = try #require(
            PeekContent.make(settings: .default, gauges: gauges, top: .init(cpu: xcode, memory: docker), cores: 10))
        #expect(content.readings.map(\.gauge.title) == ["CPU now", "Memory used", "Disk free"], "energy has no gauge")
        // 1.5 of 10 cores, in the unit of the gauge above it.
        #expect(content.readings[0].detail == .app(id: xcode.id, name: "Xcode", value: "15%"))
        #expect(content.readings[1].detail == .app(id: docker.id, name: "Docker", value: Format.memory(9 << 30)))
        #expect(content.readings[2].detail == .text("of \(Format.menuBarDisk(1_000_000_000_000))"))
        var inCores = ResourceSettings()
        inCores.cpu = .cores
        let cores = PeekContent.make(settings: inCores, gauges: gauges, top: .init(cpu: xcode, memory: nil), cores: 10)
        #expect(cores?.readings[0].detail == .app(id: xcode.id, name: "Xcode", value: Format.cores(1.5)))
        #expect(cores?.readings[1].detail == nil, "no app read yet")
    }

    @Test func aResourceTurnedOffIsLeftOutAndNothingShowsWithAllOff() {
        var settings = ResourceSettings()
        settings.measures = [.memory, .energy]
        #expect(PeekContent.make(settings: settings, gauges: gauges, top: nil)?.readings.count == 1)
        settings.measures = [.energy]
        #expect(PeekContent.make(settings: settings, gauges: gauges, top: nil) == nil)
        settings = ResourceSettings()
        settings.metered = false
        #expect(PeekContent.make(settings: settings, gauges: gauges, top: nil) == nil)
    }

    @Test func theCoresTopAppsAreRead() throws {
        // As `resources_json` writes them.
        let json = """
            {"source":"coalitions","reason":null,"reads":2,"read_ms":3,"memory_used":1,"memory_compressed":0,
             "swap_used":0,"pressure":1,
             "top":{"cpu":{"id":"/Applications/Xcode.app","name":"Xcode","value":1.5},"memory":null}}
            """
        let resources = try JSONDecoder().decode(Core.Resources.self, from: Data(json.utf8))
        #expect(resources.top == .init(cpu: xcode, memory: nil))
    }
}

/// The island's outline: what the pointer is on, and the two styles.
@MainActor
struct IslandOutlineTests {
    /// A MacBook's notch: 185 pt wide, a 32 pt menu bar; the panel is 560 × 232 pt.
    let geometry = IslandGeometry(notchWidth: 185, menuBarHeight: 32)
    let panel = CGRect(x: 0, y: 0, width: 560, height: 232)

    /// A point `x` from the panel's centre and `y` below the top of the screen.
    func point(_ x: CGFloat, below y: CGFloat) -> CGPoint { CGPoint(x: panel.midX + x, y: panel.maxY - y) }

    func contains(_ metrics: IslandMetrics, _ p: CGPoint) -> Bool {
        islandPath(metrics, band: geometry.menuBarHeight, in: panel).contains(p)
    }

    @Test func peekIgnoresPointerBesideTheNotch() {
        let rest = IslandMetrics.rest(geometry)
        #expect(contains(rest, point(0, below: 16)), "the notch's middle")
        #expect(contains(rest, point(85, below: 16)), "inside its right edge (92.5 pt)")
        #expect(!contains(rest, point(100, below: 16)), "beside it, in the menu bar")
        #expect(!contains(rest, point(0, below: 40)), "below it")
    }

    @Test func seamlessCoversTheMenuBarBesideTheNotchWhileKeepMenuBarClearDoesNot() {
        // The peek is 450 pt wide; 150 pt from the centre is beside the notch.
        let beside = point(150, below: 16)
        #expect(contains(.peek(geometry, style: .seamless), beside))
        #expect(!contains(.peek(geometry, style: .clear), beside))
        // Below the menu bar both reach as wide.
        #expect(contains(.peek(geometry, style: .clear), point(150, below: 60)))
    }

    @Test func keepMenuBarClearNeverCoversTheMenuBarBesideTheNotchWhileItGrowsOrShrinks() {
        // Every frame the springs draw while the peek opens and closes: the shape may widen only
        // below the menu bar, so the menu bar beside the notch stays uncovered throughout.
        let rest = IslandMetrics.rest(geometry)
        let open = IslandMetrics.peek(geometry, style: .clear)
        for (from, to) in [(rest, open), (open, rest)] {
            var springs = [from.width, from.height, from.radius, from.bandWidth].map { Spring(value: $0) }
            for (index, value) in [to.width, to.height, to.radius, to.bandWidth].enumerated() {
                springs[index].target = value
            }
            for frame in 0..<120 {
                for index in springs.indices { springs[index].advance(1.0 / 60) }
                let metrics = IslandMetrics(
                    width: springs[0].value, height: springs[1].value, radius: springs[2].value,
                    bandWidth: springs[3].value)
                // 4 pt beside the notch: near the top of the menu bar, and just above its lower edge.
                for below in [CGFloat(6), 31.5] {
                    #expect(
                        !contains(metrics, point(geometry.notchWidth / 2 + 4, below: below)),
                        "\(to == open ? "opening" : "closing") frame \(frame), \(below) pt down")
                }
            }
        }
    }

    @Test func theSpringSettlesOnItsTarget() {
        var spring = Spring(value: 185)
        spring.target = 450
        for _ in 0..<120 { spring.advance(1.0 / 60) }
        #expect(spring.value == 450 && !spring.isMoving, "settled within 2 s")
        var overshoot = Spring(value: 185)
        overshoot.target = 450
        var peak: CGFloat = 0
        for _ in 0..<60 {
            overshoot.advance(1.0 / 60)
            peak = max(peak, overshoot.value)
        }
        // Damping 0.8 overshoots by about 1.5%, as SwiftUI's spring does: a bounce, not a wobble.
        #expect(peak > 450 && peak < 460)
    }
}

/// Full screen: an app in front with a window exactly over the display the peek would open on.
struct IslandFullScreenTests {
    /// The main display 1512 × 982 pt; a second one above it, 1920 × 1080 pt, whose bottom
    /// edge is the main display's top.
    let main = CGRect(x: 0, y: 0, width: 1512, height: 982)
    let above = CGRect(x: -200, y: 982, width: 1920, height: 1080)

    func window(pid: pid_t, layer: Int = 0, _ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat)
        -> [String: Any]
    {
        [
            kCGWindowOwnerPID as String: pid, kCGWindowLayer as String: layer,
            kCGWindowBounds as String: CGRect(x: x, y: y, width: width, height: height).dictionaryRepresentation,
        ]
    }

    func covers(_ windows: [[String: Any]], _ display: CGRect) -> Bool {
        IslandController.coversDisplay(windows: windows, owner: 42, display: display, mainDisplayHeight: 982)
    }

    @Test func aWindowOverTheWholeDisplayIsFullScreen() {
        #expect(covers([window(pid: 42, 0, 0, 1512, 982)], main))
        // The display above starts 1080 pt above the main display's top (y = -1080 from it).
        #expect(covers([window(pid: 42, -200, -1080, 1920, 1080)], above))
    }

    @Test func aZoomedWindowAnotherAppsWindowOrAPanelIsNot() {
        #expect(!covers([window(pid: 42, 0, 33, 1512, 949)], main), "zoomed, below the menu bar")
        #expect(!covers([window(pid: 7, 0, 0, 1512, 982)], main), "another app in front")
        #expect(!covers([window(pid: 42, layer: 25, 0, 0, 1512, 982)], main), "not a document window")
        #expect(!covers([window(pid: 42, -200, -1080, 1920, 1080)], main), "another display")
    }
}

/// The island's settings as the core stores them.
struct IslandSettingsTests {
    @Test func settingsReadEveryKeyAndKeepDefaultsForMissingOnes() {
        #expect(!IslandSettings().enabled, "off on a fresh install")
        let values = ["island": "on", "island_style": "clear"]
        let settings = IslandSettings(value: { values[$0] })
        #expect(settings.enabled && settings.style == .clear)
        let partial = IslandSettings(value: { $0 == "island" ? "on" : nil })
        #expect(partial.style == .seamless, "a missing key keeps its default")
    }

    @Test func everySettingWritesTheValueItReads() {
        // Settings sends `value(for:)`'s text to the core; reading it back must give the same
        // settings, or a change in the pane would turn into another one.
        var settings = IslandSettings()
        settings.enabled = true
        settings.style = .clear
        #expect(IslandSettings(value: settings.value(for:)) == settings)
        #expect(settings.setting("island_style", to: "seamless").style == .seamless)
    }
}
