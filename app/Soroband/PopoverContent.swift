import Foundation

/// The popover's network line and what it warns about, worked out from the engine's status, so
/// the view only lays it out.
struct PopoverContent: Equatable {
    /// A share of a usage bar in one network's color; `slot` nil is the neutral color.
    struct Segment: Equatable {
        var slot: Int?
        var bytes: UInt64
    }

    enum Icon: Equatable {
        /// An app bundle, an executable or a folder, by path.
        case file(String)
        case services
        case tool
        case overhead
        case network(NetworkKind?, slot: Int?)
    }

    enum Notice: Equatable {
        /// The engine runs on interface totals: no app is credited.
        case perAppOff
        /// Two judged windows in a row in which apps and local-network bytes covered too little of
        /// the interfaces.
        case degraded
        /// Apps and local-network bytes summed to more than crossed the network.
        case overcount
        case failed
    }

    static let unknownNetworkName = "Unknown network"
    static let overheadTitle = "Other / overhead"

    /// The current network's name.
    var network: String
    var slot: Int?
    /// What crossed the interfaces on this network today, less the local-network bytes.
    var today: UInt64
    var notice: Notice?
    /// The current network is Wi‑Fi known by its router, because Location access is not allowed:
    /// the popover offers to allow it, so the network gets its name.
    var asksForLocation = false

    /// - `current`: the network bytes are booked to, nil while none is identified.
    /// - `locationAllowed`: whether macOS reveals Wi‑Fi names to the app.
    static func make(
        status: EngineStatus, registry: [RegisteredNetwork], current: Network?, locationAllowed: Bool = true
    ) -> PopoverContent {
        let index = registry.firstIndex { $0.id == current?.id }
        return PopoverContent(
            network: current?.name ?? unknownNetworkName,
            slot: index.map { NetworkColor.slot(for: registry[$0], index: $0) },
            today: status.todayNetworkInterfaces.total,
            notice: notice(for: status),
            asksForLocation: !locationAllowed && current?.key.hasPrefix("wifi-router:") == true)
    }

    static func notice(for status: EngineStatus) -> Notice? {
        switch status.state {
        case .failed: return .failed
        case .interfaceOnly: return .perAppOff
        case .starting, .perApp: break
        }
        return switch status.check {
        case .ok: nil
        case .degraded: .degraded
        case .overcount: .overcount
        }
    }

    /// The core's name for the processes of macOS itself, as one app.
    static let services = "macOS & Services"

    /// The core names apps by bundle path, executable path, "macOS & Services",
    /// "iOS Simulator", or `process:<name>` when the path is unknown.
    static func icon(forApp id: String) -> Icon {
        if id.hasPrefix("/") { return .file(id) }
        if id.hasPrefix("process:") { return .tool }
        return .services
    }
}

extension ByteCounts {
    /// What `self` holds beyond `other`, never below zero. When one direction of `other` is the
    /// larger, its excess comes off the other direction, so the total is the difference of the
    /// totals.
    func gap(minus other: ByteCounts) -> ByteCounts {
        let rx = Int64(clamping: self.rx) - Int64(clamping: other.rx)
        let tx = Int64(clamping: self.tx) - Int64(clamping: other.tx)
        if rx < 0 { return ByteCounts(rx: 0, tx: UInt64(max(0, tx + rx))) }
        if tx < 0 { return ByteCounts(rx: UInt64(max(0, rx + tx)), tx: 0) }
        return ByteCounts(rx: UInt64(rx), tx: UInt64(tx))
    }
}
