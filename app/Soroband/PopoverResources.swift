import Foundation

/// What the popover lists: the gauge picked, and how.
struct PopoverSelection: Codable, Hashable {
    var measure = ResourceMeasure.cpu
    /// Today's sums rather than now.
    var today = false
    /// Under disk, what was read and written rather than what takes up the space.
    var activity = false

    enum List: Equatable { case now, today, space }

    var list: List {
        if measure == .disk, !activity { return .space }
        return today ? .today : .now
    }
}

/// The popover's gauges and the list behind the one picked, worked out from the core's answers so
/// the view only lays it out.
struct PopoverResources: Equatable {
    struct Gauge: Equatable, Identifiable {
        var measure: ResourceMeasure
        var value: String
        /// What the value is of: "12 cores", "free of 995 GB".
        var caption: String
        /// The used share, 0 to 1; nil while unknown.
        var usedShare: Double?
        /// The used share in each minute of the last hour, nil for a minute not recorded; empty
        /// for the disk, whose space hardly moves in an hour.
        var history: [Double?]
        var id: ResourceMeasure { measure }
    }

    struct Row: Equatable, Identifiable {
        var id: String
        var title: String
        var icon: PopoverContent.Icon
        /// The measure's number, which the bar is scaled by.
        var value: UInt64
        /// The value as it reads: "18%", "1 h 12 min", "3.1 GB".
        var text: String
        /// The folders a disk row is made of; empty for a row that does not open.
        var parts: [DiskSpace.Part] = []
        /// This app is what a warning about the measure is about.
        var isWarned = false
    }

    /// What stands around the disk's space list.
    enum Space: Equatable {
        /// Never measured: the first walk waits for the user.
        case setup(fullAccess: Bool, failed: Bool)
        /// The first walk is under way, `found` bytes of `used` so far.
        case progress(found: UInt64, used: UInt64)
        case measured(at: Date, access: Access, updating: Bool)
    }

    /// Whether the protected folders are in the disk's list.
    enum Access: Equatable {
        case counted
        /// Soroband may read them now, but the list was measured before.
        case given
        case missing
    }

    /// The most urgent problem of the Mac; nil while nothing is wrong.
    var problem: Warning?
    /// The gauges of the shown resources: CPU, memory and disk, in that order.
    var gauges: [Gauge]
    /// The selection shown: its measure is one with a gauge.
    var selection: PopoverSelection
    var rows: [Row]
    /// What macOS itself uses, as its text; nil when none, or for the disk's space. It is no row:
    /// it is many processes, and nobody can quit it.
    var system: String?
    /// Nil unless the list is the disk's space and has been read.
    var space: Space?
    /// The space listed is the start-up disk's while the gauge shows another volume.
    var isOtherVolume = false
    /// The resource read falls back to the user's own processes, now or in some of today's hours.
    var fallback: Bool
    /// The list has been read.
    var loaded: Bool

    /// Rows the list scrolls through; History has the rest.
    static let mostRows = 25

    /// Each answer is nil until it is read.
    /// - `reading`: the resource read now.
    /// - `today`: today's resources per app.
    /// - `minutes`: the last hour's gauges.
    /// - `warnings`: what is wrong now, the most urgent first.
    /// - `canReadAll`: whether Soroband has Full Disk Access.
    static func make(
        settings: ResourceSettings, gauges: Gauges, selection: PopoverSelection, reading: ResourceNow? = nil,
        today: ResourceHistoryData? = nil, minutes: MinuteRecord? = nil, disk: DiskSpace? = nil,
        warnings: [Warning] = [], canReadAll: Bool = false, diskFailed: Bool = false, cores: Int = Gauges.cores,
        now: Date = .now
    ) -> PopoverResources {
        let shown = settings.shown.filter { $0 != .energy }
        var selection = selection
        if !shown.contains(selection.measure) { selection.measure = shown.first ?? selection.measure }
        var content = PopoverResources(
            problem: warnings.first,
            gauges: shown.compactMap { measure in
                settings.reading(measure, gauges: gauges, cores: cores).map {
                    Gauge(
                        measure: measure, value: $0.value,
                        caption: caption(measure, settings: settings, gauges: gauges, cores: cores),
                        usedShare: $0.usedShare,
                        history: measure == .disk
                            ? [] : history(measure, settings: settings, minutes: minutes, now: now))
                }
            },
            selection: selection, rows: [], fallback: gauges.fallback, loaded: false)
        let measure = selection.measure
        switch selection.list {
        case .now:
            // The first read has footprints but no rates yet.
            guard let reading, measure == .memory || reading.seconds > 0 else { break }
            content.loaded = true
            content.fallback = content.fallback || reading.fallback
            content.list(reading.apps, by: measure) {
                used($0, measure: measure, settings: settings, seconds: reading.seconds, cores: cores)
            }
        case .today:
            guard let today else { break }
            content.loaded = true
            content.fallback = content.fallback || today.total.fallback
            content.list(today.apps, by: measure) {
                measure == .memory ? Format.appMemory($0) : Format.resource($0, measure: measure)
            }
        case .space:
            content.fallback = false
            content.isOtherVolume = settings.diskVolume != ResourceSettings.startupVolume
            guard let disk else { break }
            content.loaded = true
            content.rows = disk.rows.prefix(mostRows).map {
                Row(
                    id: $0.id, title: $0.name, icon: $0.icon, value: $0.bytes, text: Format.bytes($0.bytes),
                    parts: $0.parts.count > 1 ? $0.parts : [])
            }
            content.space =
                if disk.measured {
                    .measured(
                        at: Date(timeIntervalSince1970: TimeInterval(disk.refreshed ?? 0)),
                        access: disk.fullAccess ? .counted : canReadAll ? .given : .missing, updating: disk.measuring)
                } else if disk.measuring {
                    .progress(found: disk.found, used: disk.used)
                } else {
                    .setup(fullAccess: canReadAll, failed: diskFailed)
                }
        }
        let warned = warnings.filter { $0.kind.measure == measure }.compactMap(\.app?.id)
        for index in content.rows.indices { content.rows[index].isWarned = warned.contains(content.rows[index].id) }
        return content
    }

    /// The list is still being read, or the disk's first walk has found nothing yet.
    var isReading: Bool {
        if case .progress = space { return rows.isEmpty }
        return !loaded
    }

    /// The value that fills a bar: the first row's.
    var scale: UInt64 { max(rows.first?.value ?? 0, 1) }

    private mutating func list(
        _ apps: [ResourceHistoryData.App], by measure: ResourceMeasure, text: (UInt64) -> String
    ) {
        system = apps.first { $0.id == PopoverContent.services }.map { $0.sum.value(measure) }
            .flatMap { $0 > 0 ? text($0) : nil }
        // Sorted here too: the answer on screen may still be the last measure's while the next is read.
        rows = apps.filter { $0.sum.value(measure) > 0 && $0.id != PopoverContent.services }
            .sorted { ($0.sum.value(measure), $1.name) > ($1.sum.value(measure), $0.name) }
            .prefix(Self.mostRows)
            .map {
                Row(
                    id: $0.id, title: $0.name, icon: PopoverContent.icon(forApp: $0.id),
                    value: $0.sum.value(measure), text: text($0.sum.value(measure)))
            }
    }

    /// What an app uses now, in the gauge's own terms: a share of the whole Mac's CPU or cores'
    /// worth, memory, or bytes read and written a second.
    private static func used(
        _ value: UInt64, measure: ResourceMeasure, settings: ResourceSettings, seconds: Double, cores: Int
    ) -> String {
        switch measure {
        case .cpu:
            let busy = Double(value) / 1e9 / seconds
            if settings.cpu == .cores { return busy < 0.1 ? "< 0.1" : Format.cores(busy) }
            let share = busy / Double(max(cores, 1))
            return share < 0.01 ? "< 1%" : Format.percent(share)
        case .memory: return Format.appMemory(value)
        case .disk, .energy: return Format.speed(UInt64(Double(value) / seconds))
        }
    }

    private static func caption(
        _ measure: ResourceMeasure, settings: ResourceSettings, gauges: Gauges, cores: Int
    ) -> String {
        func amount(isUsed: Bool, unit: ResourceSettings.Unit, total: String?) -> String {
            let word = isUsed ? "used" : "free"
            return unit == .amount ? total.map { "\(word) of \($0)" } ?? word : word
        }
        switch measure {
        case .cpu: return settings.cpu == .cores ? "of \(cores) cores" : "\(cores) cores"
        case .memory:
            if settings.memory == .pressure { return "pressure" }
            return amount(
                isUsed: settings.memory == .used, unit: settings.memoryUnit,
                total: Format.wholeMemory(gauges.memoryTotal))
        case .disk:
            return amount(
                isUsed: settings.disk == .used, unit: settings.diskUnit,
                total: gauges.volumeSize.map(Format.menuBarDisk))
        case .energy: return ""
        }
    }

    /// Minutes in the gauges' little charts.
    static let historyMinutes = 60

    private static func history(
        _ measure: ResourceMeasure, settings: ResourceSettings, minutes: MinuteRecord?, now: Date
    ) -> [Double?] {
        guard let minutes else { return [] }
        let first = Int64(now.timeIntervalSince1970) / 60 - Int64(historyMinutes)
        var shares = [Double?](repeating: nil, count: historyMinutes)
        for minute in minutes.minutes {
            let index = Int(minute.start / 60 - first)
            guard shares.indices.contains(index) else { continue }
            shares[index] = settings.reading(measure, gauges: minute.gauges)?.usedShare
        }
        return shares
    }
}

/// What each app uses now (`soroband_now_json`): counters over the `seconds` since the read before.
struct ResourceNow: Decodable, Equatable {
    var seconds: Double
    var fallback: Bool
    var apps: [ResourceHistoryData.App]
}

extension Format {
    /// A resource total as it reads in a list: CPU time, a footprint, disk bytes or energy.
    static func resource(_ value: UInt64, measure: ResourceMeasure) -> String {
        switch measure {
        case .cpu: cpuTime(nanoseconds: value)
        case .memory, .disk: bytes(value)
        case .energy: energy(nanojoules: value)
        }
    }

    /// An app's memory, in the gauges' binary units: "2.1 GB", or whole megabytes below one: "640 MB".
    static func appMemory(_ bytes: UInt64) -> String {
        bytes < 1 << 30 ? "\(bytes >> 20) MB" : memory(bytes)
    }

    /// CPU time: "1 h 12 min", "38 min", "45 s", "< 1 s"; whole units, rounded down.
    static func cpuTime(nanoseconds: UInt64) -> String {
        let seconds = nanoseconds / 1_000_000_000
        if seconds == 0 { return "< 1 s" }
        if seconds < 60 { return "\(seconds) s" }
        let minutes = seconds / 60
        if minutes < 60 { return "\(minutes) min" }
        return minutes % 60 == 0 ? "\(minutes / 60) h" : "\(minutes / 60) h \(minutes % 60) min"
    }

    /// Energy in watt-hours: "18 Wh", "0.4 Wh", "3.1 kWh"; "< 0.1 Wh" below a tenth.
    static func energy(nanojoules: UInt64) -> String {
        let wattHours = Double(nanojoules) / 3.6e12
        if wattHours < 0.1 { return "< 0.1 Wh" }
        if wattHours < 10 {
            return "\(((wattHours * 10).rounded(.down) / 10).formatted(.number.precision(.fractionLength(1)))) Wh"
        }
        if wattHours < 1000 { return "\(Int(wattHours)) Wh" }
        let kilo = (wattHours / 100).rounded(.down) / 10
        return "\(kilo.formatted(.number.precision(.fractionLength(1)))) kWh"
    }
}
