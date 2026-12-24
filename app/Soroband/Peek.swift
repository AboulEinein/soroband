import Foundation

/// What the peek shows: each resource's gauge now, and under it the app that used the most CPU or
/// memory at the engine's last resource read, which can be a minute old, or the disk's size; and a
/// line saying what is wrong with the Mac, while something is.
struct PeekContent: Equatable {
    enum Detail: Equatable {
        /// An app, and what it uses: "12%", "9.1 GB".
        case app(id: String, name: String, value: String)
        case text(String)
    }

    struct Reading: Equatable {
        var gauge: GaugeReading
        /// Nil while unknown.
        var detail: Detail?
    }

    /// CPU, memory and disk, less those Settings › Resources turns off.
    var readings: [Reading]
    /// "Memory is running low": the most urgent problem.
    var problem: String?

    /// Nil with nothing to show: the resource meter, or each of the three resources, is off.
    static func make(
        settings: ResourceSettings, gauges: Gauges, top: Core.TopApps?, warnings: [Warning] = [],
        cores: Int = Gauges.cores
    ) -> PeekContent? {
        func app(_ app: Core.TopApps.App?, _ value: (Double) -> String) -> Detail? {
            app.map { .app(id: $0.id, name: $0.name, value: value($0.value)) }
        }
        let readings = settings.shown.compactMap { measure -> Reading? in
            guard let gauge = settings.reading(measure, gauges: gauges, cores: cores) else { return nil }
            let detail: Detail? =
                switch measure {
                case .cpu:
                    app(top?.cpu) {
                        settings.cpu == .cores ? Format.cores($0) : Format.percent($0 / Double(max(cores, 1)))
                    }
                case .memory: app(top?.memory) { Format.memory(UInt64($0)) }
                case .disk: gauges.volumeSize.flatMap { $0 > 0 ? .text("of \(Format.menuBarDisk($0))") : nil }
                case .energy: nil
                }
            return Reading(gauge: gauge, detail: detail)
        }
        return readings.isEmpty ? nil : PeekContent(readings: readings, problem: warnings.first?.title)
    }
}

/// When the peek opens and closes: it opens once the pointer rested on the notch for `delay`, and
/// closes `delay` after the pointer left or at a click. Times are seconds of uptime.
struct PeekState: Equatable {
    static let delay: TimeInterval = 0.4

    private(set) var isOpen = false
    /// When it opens, or closes while open; nil while neither is due.
    private(set) var nextChange: TimeInterval?

    mutating func hover(_ inside: Bool, now: TimeInterval) {
        nextChange = inside == isOpen ? nil : now + Self.delay
    }

    /// Closes the open peek; it opens again once the pointer left the notch and came back.
    mutating func click() {
        guard isOpen else { return }
        self = PeekState()
    }

    mutating func advance(now: TimeInterval) {
        guard let nextChange, nextChange <= now else { return }
        isOpen.toggle()
        self.nextChange = nil
    }
}
