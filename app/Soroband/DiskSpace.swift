import Foundation
import IOKit.ps

/// What takes up the start-up disk, as last measured (`soroband_disk_json`).
struct DiskSpace: Decodable, Equatable {
    struct Part: Decodable, Equatable {
        let name: String
        let path: String
        let bytes: UInt64
    }

    struct Row: Decodable, Equatable {
        enum Kind: String, Decodable { case app, folder, system, unseen }

        let id: String
        let name: String
        let kind: Kind
        let bytes: UInt64
        let parts: [Part]

        var icon: PopoverContent.Icon {
            switch kind {
            case .app, .folder: .file(id)
            case .system: .services
            case .unseen: .overhead
            }
        }
    }

    /// A whole walk has finished; until then the rows are what the one under way found so far.
    let measured: Bool
    let measuring: Bool
    /// The disk was measured with Full Disk Access.
    let fullAccess: Bool
    /// Unix time.
    let refreshed: Int64?
    /// Bytes found, of the volume's `used`.
    let found: UInt64
    let used: UInt64
    let rows: [Row]

    enum CodingKeys: String, CodingKey {
        case measured, measuring, refreshed, found, used, rows
        case fullAccess = "full_access"
    }
}

/// Measures the disk in a process of its own, this executable with `flag`, so neither the menu bar
/// process nor the popover pays for it.
@MainActor
enum DiskMeasuring {
    nonisolated static let flag = "--measure-disk"
    private nonisolated static let mayWalkFlag = "--may-walk"

    /// A list measured this recently is shown as it is.
    nonisolated static let fresh: TimeInterval = 600

    static let fullDiskAccessSettings = URL(
        string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")!

    private static var process: Process?

    static var isRunning: Bool { process?.isRunning == true }

    /// The last measuring started here ended without a table.
    static var hasFailed: Bool {
        guard let process, !process.isRunning else { return false }
        return process.terminationStatus != 0
    }

    /// Starts measuring, unless it runs. `mayWalk` allows the minutes of a whole walk; without it
    /// only a refresh runs.
    static func start(mayWalk: Bool) {
        guard !isRunning, let executable = Bundle.main.executableURL else { return }
        let process = Process()
        process.executableURL = executable
        // It outlives this process, whose linger can end during a walk, and ends with Soroband:
        // the menu bar process, which started this one.
        process.arguments = [flag, String(getppid())] + (mayWalk ? [mayWalkFlag] : [])
        // This process's output is its line to the menu bar process.
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = FileHandle.nullDevice
        process.qualityOfService = .utility
        do {
            try process.run()
            self.process = process
        } catch {
            NSLog("Soroband: the disk could not be measured: %@", error.localizedDescription)
        }
    }

    /// In the measuring process: measures and returns the exit status.
    nonisolated static func run(_ arguments: [String]) -> Int32 {
        guard let first = arguments.first, let parent = pid_t(first), parent > 1 else { return 2 }
        let source = DispatchSource.makeProcessSource(identifier: parent, eventMask: .exit, queue: .global())
        source.setEventHandler { exit(0) }
        source.resume()
        // It may have quit before the source watched it.
        guard kill(parent, 0) == 0 else { return 0 }
        return withExtendedLifetime(source) {
            Core.measureDisk(mayWalk: arguments.contains(mayWalkFlag)) ? 0 : 1
        }
    }

    /// Whether `space` should be measured again now that someone looks at it. Access given or taken
    /// since matters only to a whole walk.
    nonisolated static func isDue(_ space: DiskSpace, canReadAll: Bool, mayWalk: Bool, now: Date = .now) -> Bool {
        guard space.measured, !space.measuring else { return false }
        return mayWalk && canReadAll != space.fullAccess
            || now.timeIntervalSince1970 - TimeInterval(space.refreshed ?? 0) > fresh
    }

    /// Whether the Mac runs on a charger: a whole walk nobody asked for waits for it.
    static var isOnCharger: Bool {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue() else { return true }
        return IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() as String? != kIOPMBatteryPowerKey
    }
}
