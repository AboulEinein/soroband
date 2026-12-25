import Foundation
import Testing

@testable import Soroband

/// The popover's gauges and lists from numbers worked out by hand.
struct PopoverResourcesTests {
    let gauges = Gauges(
        on: true, cpuBusy: 0.23, memoryUsed: 23_000_000_000, memoryLevel: 60, pressure: 1,
        volumeFree: 212_000_000_000, volumeSize: 994_000_000_000, memoryTotal: 34_359_738_368)

    static func app(_ name: String, cpu: UInt64 = 0, footprint: UInt64 = 0, read: UInt64 = 0, written: UInt64 = 0)
        -> ResourceHistoryData.App
    {
        .init(
            id: "/Applications/\(name).app", name: name,
            sum: ResourceSum(cpu: cpu, read: read, written: written, footprint: footprint))
    }

    /// Over 2 seconds on 10 cores: Xcode kept 5 cores busy, Safari a fifth of one, Mail none.
    let reading = ResourceNow(
        seconds: 2, fallback: false,
        apps: [
            app("Safari", cpu: 400_000_000, footprint: 2 << 30, read: 3_000_000, written: 1_000_000),
            app("Xcode", cpu: 10_000_000_000, footprint: 1 << 30),
            app("Mail", footprint: 4 << 30),
        ])

    /// Xcode used CPU for 72 minutes today, Safari for 38; Mail none, but the most memory.
    let today = ResourceHistoryData(
        firstHour: 0, total: .zero, previous: nil, bars: [],
        apps: [
            app("Mail", footprint: 9 << 30), app("Safari", cpu: 38 * 60_000_000_000, footprint: 100),
            app("Xcode", cpu: 72 * 60_000_000_000, footprint: 100),
        ], busiestDay: nil, days: 1, heatmap: [])

    func make(
        _ selection: PopoverSelection = PopoverSelection(), settings: ResourceSettings = .default,
        reading: ResourceNow? = nil, today: ResourceHistoryData? = nil, minutes: MinuteRecord? = nil,
        disk: DiskSpace? = nil, warnings: [Warning] = [], canReadAll: Bool = false, now: Date = .now
    ) -> PopoverResources {
        PopoverResources.make(
            settings: settings, gauges: gauges, selection: selection, reading: reading, today: today,
            minutes: minutes, disk: disk, warnings: warnings, canReadAll: canReadAll, cores: 10, now: now)
    }

    @Test func nowReadsInTheGaugesTermsLargestFirst() {
        let cpu = make(reading: reading)
        #expect(cpu.rows.map(\.title) == ["Xcode", "Safari"], "Mail uses none")
        #expect(cpu.rows.map(\.text) == ["50%", "2%"], "of the whole Mac, as the gauge is")
        var cores = ResourceSettings.default
        cores.cpu = .cores
        #expect(make(settings: cores, reading: reading).rows.map(\.text) == ["5.0", "0.2"])
        #expect(make(.init(measure: .memory), reading: reading).rows.map(\.text) == ["4.0 GB", "2.0 GB", "1.0 GB"])
        let disk = make(.init(measure: .disk, activity: true), reading: reading)
        #expect(disk.rows.map(\.text) == ["2 MB/s"], "4 MB read and written in 2 seconds")
    }

    /// The first read after the popover opens has no rates: a list of zeros would read as idle.
    @Test func theFirstReadListsMemoryOnly() {
        var first = reading
        first.seconds = 0
        #expect(!make(reading: first).loaded)
        #expect(make(.init(measure: .memory), reading: first).rows.count == 3)
    }

    /// An idle Mac and a list not read yet both have no rows; only one of them is still loading.
    @Test func onlyAListWithNoAnswerYetIsReading() {
        #expect(make().isReading)
        var idle = reading
        idle.apps = []
        #expect(!make(reading: idle).isReading, "nothing uses the CPU")
        let walk = DiskSpace(
            measured: false, measuring: true, fullAccess: true, refreshed: nil, found: 0, used: 1, rows: [])
        #expect(make(.init(measure: .disk), disk: walk).isReading, "the first walk has found nothing yet")
        let measured = DiskSpace(
            measured: true, measuring: false, fullAccess: true, refreshed: 0, found: 1, used: 1, rows: [])
        #expect(!make(.init(measure: .disk), disk: measured).isReading)
    }

    @Test func todayListsTheDaysSums() {
        #expect(make(.init(today: true), today: today).rows.map(\.text) == ["1 h 12 min", "38 min"])
        #expect(make(.init(measure: .memory, today: true), today: today).rows.first?.text == "9.0 GB")
        #expect(!make(.init(today: true), reading: reading).loaded, "what is used now is not today's")
    }

    /// Memory running low is no reason to mark the app in the CPU's list, and the other way round.
    @Test func aWarningShowsItsLineAndMarksItsAppInItsOwnList() {
        func warning(_ kind: Warning.Kind, _ name: String) -> Warning {
            let app = Core.TopApps.App(id: "/Applications/\(name).app", name: name, value: 5)
            return Warning(kind: kind, since: 0, app: app, free: nil, notify: true)
        }
        let warnings = [warning(.memory, "Mail"), warning(.cpu, "Xcode")]
        func marked(_ resources: PopoverResources) -> [String] { resources.rows.filter(\.isWarned).map(\.title) }
        let cpu = make(reading: reading, warnings: warnings)
        #expect(cpu.problem == warnings[0], "the most urgent, whatever is listed")
        #expect(marked(cpu) == ["Xcode"])
        #expect(marked(make(.init(measure: .memory), reading: reading, warnings: warnings)) == ["Mail"])
        #expect(marked(make(.init(measure: .disk, activity: true), reading: reading, warnings: warnings)) == [])
        let calm = make(reading: reading)
        #expect(calm.problem == nil && marked(calm) == [])
    }

    @Test func gaugesSayWhatTheyAreOf() {
        #expect(make().gauges.map(\.value) == ["23%", "21.4 GB", "212 GB"])
        #expect(make().gauges.map(\.caption) == ["10 cores", "used of 32 GB", "free of 994 GB"])
        var settings = ResourceSettings()
        (settings.cpu, settings.memory, settings.diskUnit) = (.cores, .pressure, .percent)
        #expect(make(settings: settings).gauges.map(\.caption) == ["of 10 cores", "pressure", "free"])
    }

    @Test func aGaugeNotShownGivesWayToTheFirstShown() {
        var settings = ResourceSettings()
        settings.measures = [.memory, .energy]
        let resources = make(settings: settings, reading: reading)
        #expect(resources.gauges.map(\.measure) == [.memory], "energy has no gauge")
        #expect(resources.selection.measure == .memory)
        #expect(resources.rows.first?.title == "Mail")
        settings.metered = false
        #expect(make(settings: settings).gauges.isEmpty)
    }

    /// The Mac slept from 3 to 58 minutes ago: the chart must not draw a line across it.
    @Test func theLastHourKeepsItsGaps() {
        let now = Date(timeIntervalSince1970: 1_793_059_200 + 30)
        let minute = { (back: Int64, busy: Double) in
            MinuteRecord.Minute(
                start: 1_793_059_200 - back * 60, cpuBusy: busy, memoryUsed: nil, memoryLevel: nil, pressure: nil,
                volumeFree: nil, volumeSize: nil)
        }
        let minutes = MinuteRecord(
            firstMinute: nil, minutes: [minute(61, 1), minute(60, 0.5), minute(2, 0.25), minute(1, 0.75)])
        let cpu = make(minutes: minutes, now: now).gauges[0].history
        #expect(cpu.count == 60)
        #expect(cpu.first == 0.5)
        #expect(cpu[57...] == [nil, 0.25, 0.75])
        #expect(cpu[1..<58].allSatisfy { $0 == nil })
    }

    @Test func theFallbackShowsWhenTheReadFallsBackNowOrDidToday() {
        var fallback = reading
        fallback.fallback = true
        #expect(make(reading: fallback).fallback)
        let earlier = ResourceHistoryData(
            firstHour: 0, total: ResourceSum(fallback: true), previous: nil, bars: [], apps: [], busiestDay: nil,
            days: 1, heatmap: [])
        #expect(make(.init(today: true), today: earlier).fallback)
        #expect(!make(reading: reading, today: earlier).fallback, "now reads every app")
        #expect(!make(.init(measure: .disk), reading: fallback).fallback, "disk space has nothing to do with it")
    }

    func disk(measured: Bool, measuring: Bool = false, fullAccess: Bool = false) -> DiskSpace {
        let part = DiskSpace.Part(name: "~/code/one", path: "/Users/me/code/one", bytes: 6)
        return DiskSpace(
            measured: measured, measuring: measuring, fullAccess: fullAccess, refreshed: measured ? 100 : nil, found: 5,
            used: 9,
            rows: [
                .init(id: "/Users/me/code", name: "~/code", kind: .folder, bytes: 9, parts: [part, part]),
                .init(id: "macOS", name: "macOS", kind: .system, bytes: 3, parts: [part]),
            ])
    }

    /// Under the disk gauge the list is the space, so the two never tell different stories; what
    /// was read and written takes a choice.
    @Test func theDiskListsItsSpaceUnlessAskedForItsActivity() {
        let space = make(.init(measure: .disk, today: true), today: today, disk: disk(measured: true))
        #expect(space.selection.list == .space)
        #expect(space.rows.map(\.title) == ["~/code", "macOS"])
        #expect(space.rows.map(\.parts.count) == [2, 0], "a row of one folder has nothing to open")
        #expect(PopoverSelection(measure: .disk, today: true, activity: true).list == .today)
        #expect(PopoverSelection(measure: .cpu, activity: false).list == .now)
    }

    @Test func theFirstWalkWaitsForTheUserAndThenShowsItsProgress() {
        let selection = PopoverSelection(measure: .disk)
        #expect(make(selection).space == nil, "not read yet")
        #expect(make(selection, disk: disk(measured: false)).space == .setup(fullAccess: false, failed: false))
        #expect(
            make(selection, disk: disk(measured: false), canReadAll: true).space
                == .setup(fullAccess: true, failed: false))
        #expect(make(selection, disk: disk(measured: false, measuring: true)).space == .progress(found: 5, used: 9))
        #expect(
            make(selection, disk: disk(measured: true, measuring: true)).space
                == .measured(at: Date(timeIntervalSince1970: 100), access: .missing, updating: true))
        // Access given after the list was measured: it does not count the folders yet.
        #expect(
            make(selection, disk: disk(measured: true), canReadAll: true).space
                == .measured(at: Date(timeIntervalSince1970: 100), access: .given, updating: false))
    }

    /// What macOS itself uses stands under the list: it is no app anyone can quit, and as the
    /// largest row it would shrink every app's bar.
    @Test func macOSItselfIsNoRow() {
        var reading = reading
        reading.apps.append(
            .init(
                id: "macOS & Services", name: "macOS & Services",
                sum: ResourceSum(cpu: 12_000_000_000, footprint: 6 << 30)))
        let cpu = make(reading: reading)
        #expect(cpu.rows.map(\.title) == ["Xcode", "Safari"])
        #expect(cpu.system == "60%")
        #expect(cpu.scale == 10_000_000_000)
        #expect(make(.init(measure: .memory), reading: reading).system == "6.0 GB")
        #expect(make(.init(measure: .disk, activity: true), reading: reading).system == nil, "it used none")
    }

    /// The gauge can show another volume, but only the start-up disk is measured.
    @Test func theSpaceListSaysWhoseItIsWhenTheGaugeShowsAnotherVolume() {
        var settings = ResourceSettings()
        #expect(!make(.init(measure: .disk), settings: settings, disk: disk(measured: true)).isOtherVolume)
        settings.diskVolume = "/Volumes/Backup"
        #expect(make(.init(measure: .disk), settings: settings, disk: disk(measured: true)).isOtherVolume)
        #expect(!make(settings: settings, reading: reading).isOtherVolume)
    }

    @Test func theDiskIsMeasuredAgainWhenItsListIsOldOrTheAccessChanged() {
        let due = { (space: DiskSpace, canReadAll: Bool, after: Double, mayWalk: Bool) in
            DiskMeasuring.isDue(
                space, canReadAll: canReadAll, mayWalk: mayWalk, now: Date(timeIntervalSince1970: 100 + after))
        }
        #expect(!due(disk(measured: true), false, 60, true))
        #expect(due(disk(measured: true), false, 601, false))
        #expect(due(disk(measured: true), true, 60, true), "Full Disk Access was given")
        #expect(!due(disk(measured: true), true, 60, false), "on battery a refresh would change nothing")
        #expect(!due(disk(measured: true, measuring: true), false, 601, true))
        #expect(!due(disk(measured: false), false, 601, true), "the first walk is the user's to start")
    }

    @Test func theCoresAnswersDecode() throws {
        let now = try JSONDecoder().decode(
            ResourceNow.self,
            from: Data(
                #"""
                {"seconds": 2.5, "fallback": true, "apps": [{"id": "macos", "name": "macOS", "cpu": 7, "billed": 0,
                 "read": 1, "written": 2, "energy": 0, "footprint": 9, "peak": 9, "fallback": true}]}
                """#.utf8))
        #expect(now.seconds == 2.5 && now.fallback && now.apps[0].sum.cpu == 7)
        let disk = try JSONDecoder().decode(
            DiskSpace.self,
            from: Data(
                #"""
                {"measured": false, "measuring": true, "full_access": true, "refreshed": null, "found": 1, "used": 2,
                 "rows": [{"id": "unseen", "name": "Snapshots", "kind": "unseen", "bytes": 3, "parts": []}]}
                """#.utf8))
        #expect(disk.fullAccess && disk.refreshed == nil && disk.rows[0].kind == .unseen)
    }

    @Test func anAppsMemoryReadsInMegabytesBelowAGigabyte() {
        #expect(Format.appMemory((640 << 20) + 5) == "640 MB")
        #expect(Format.appMemory((1 << 30) - 1) == "1023 MB")
        #expect(Format.appMemory(1 << 30) == "1.0 GB")
    }

    @Test func totalsReadAsTimeBytesAndWattHours() {
        #expect(Format.cpuTime(nanoseconds: 999_999_999) == "< 1 s")
        #expect(Format.cpuTime(nanoseconds: 45_500_000_000) == "45 s")
        #expect(Format.cpuTime(nanoseconds: 3_600_000_000_000) == "1 h")
        #expect(Format.cpuTime(nanoseconds: 4_320_000_000_000) == "1 h 12 min")
        // 18 Wh is 64.8 kJ.
        #expect(Format.energy(nanojoules: 64_800_000_000_000) == "18 Wh")
        #expect(Format.energy(nanojoules: 1_440_000_000_000) == "0.4 Wh")
        #expect(Format.energy(nanojoules: 100_000_000_000) == "< 0.1 Wh")
        #expect(Format.energy(nanojoules: 11_160_000_000_000_000) == "3.1 kWh")
        #expect(Format.resource(1_500_000, measure: .disk) == "1.5 MB")
    }
}
