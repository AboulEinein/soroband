import Foundation
import Testing

@testable import Soroband

@MainActor
struct WarningsTests {
    let docker = Core.TopApps.App(id: "/Applications/Docker.app", name: "Docker", value: 9 * 1_073_741_824)
    let xcode = Core.TopApps.App(id: "/Applications/Xcode.app", name: "Xcode", value: 3.24)

    @Test func aProblemIsNotifiedOnceHoweverLongItLastsAndReadOnlyWhenItChanges() {
        let warnings = Warnings()
        let memory = Warning(kind: .memory, since: 100, app: docker, free: nil, notify: true)
        let cpu = Warning(kind: .cpu, since: 50, app: xcode, free: nil, notify: true)
        var list = [memory]
        var reads = 0
        var sent: [Warning] = []
        func poll(_ revision: UInt64) {
            let read = {
                reads += 1
                return list
            }
            warnings.polled(revision: revision, read: read) { sent.append($0) }
        }
        poll(0)
        #expect(reads == 0, "nothing wrong, nothing read")
        poll(1)
        poll(1)
        #expect(reads == 1 && sent == [memory])
        // A second problem: the first one is not sent again.
        list = [memory, cpu]
        poll(2)
        #expect(sent == [memory, cpu])
        poll(0)
        #expect(warnings.current == [] && reads == 2)
        // Back soon after: shown, not sent.
        list = [Warning(kind: .memory, since: 900, app: docker, free: nil, notify: false)]
        poll(4)
        #expect(warnings.current == list && sent.count == 2)
    }

    @Test func theCoresWarningsAreRead() throws {
        // As `resources_json` writes them.
        let json = """
            {"source":"coalitions","warnings":[
             {"kind":"disk","since":7,"app":null,"free":9000000000,"notify":true},
             {"kind":"cpu","since":8,"app":{"id":"/Applications/Xcode.app","name":"Xcode","value":3.24},
              "free":null,"notify":false}]}
            """
        let resources = try JSONDecoder().decode(Core.Resources.self, from: Data(json.utf8))
        #expect(
            resources.warnings == [
                Warning(kind: .disk, since: 7, app: nil, free: 9_000_000_000, notify: true),
                Warning(kind: .cpu, since: 8, app: xcode, free: nil, notify: false),
            ])
    }

    @Test func eachNotificationSaysWhatIsWrongAndWhatIsBehindIt() {
        let now = Date(timeIntervalSince1970: 630)
        let cpu = Warning(kind: .cpu, since: 0, app: xcode, free: nil, notify: true)
        #expect(cpu.title == "Xcode is using a lot of CPU")
        #expect(cpu.detail(now: now) == "About \(Format.cores(3.24)) cores for the last 10 minutes.")
        let memory = Warning(kind: .memory, since: 0, app: docker, free: nil, notify: true)
        #expect(memory.detail(now: now) == "Docker uses the most: \(Format.appMemory(9 << 30)).")
        let disk = Warning(kind: .disk, since: 0, app: nil, free: 9_000_000_000, notify: true)
        #expect(disk.detail(now: now).hasPrefix("\(Format.bytes(9_000_000_000)) left."))
    }

    @Test func thePeekShowsTheMostUrgentProblemAndGrowsForIt() throws {
        let gauges = Gauges(on: true, cpuBusy: 0.9, memoryUsed: 30 << 30, memoryTotal: 32 << 30)
        let disk = Warning(kind: .disk, since: 0, app: nil, free: 1, notify: true)
        let memory = Warning(kind: .memory, since: 0, app: docker, free: nil, notify: true)
        let content = try #require(
            PeekContent.make(settings: .default, gauges: gauges, top: nil, warnings: [memory, disk]))
        #expect(content.problem == "Memory is running low")
        #expect(PeekContent.make(settings: .default, gauges: gauges, top: nil)?.problem == nil)
        let geometry = IslandGeometry(notchWidth: 185, menuBarHeight: 32)
        let height = { IslandMetrics.peek(geometry, style: .clear, hasProblem: $0).height }
        #expect(height(true) > height(false))
        // The line itself fits in the room it gets.
        let view = PeekView.view(content)
        view.frame = CGRect(x: 0, y: 0, width: 450, height: height(true) - geometry.menuBarHeight)
        view.layoutSubtreeIfNeeded()
        let line = try #require(view.subviews.last)
        #expect(line.frame.minY >= 8 && line.frame.maxX <= 430)
    }

    @Test func aWarningTurnedOffIsStoredAsTheCoreReadsIt() {
        let all = Warning.Kind.allCases
        #expect(ResourceSettingsView.warnings(all, .memory, false) == "cpu,disk")
        #expect(ResourceSettingsView.warnings([.disk], .cpu, true) == "cpu,disk")
        #expect(ResourceSettingsView.warnings([.disk], .disk, false) == "none")
        #expect(ResourceSettings { $0 == "warnings" ? "disk" : nil }.warnings == [.disk])
        #expect(ResourceSettings { $0 == "warnings" ? "none" : nil }.warnings == [])
        #expect(ResourceSettings { _ in nil }.warnings == all)
    }
}
