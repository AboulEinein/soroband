import AppKit
import UserNotifications

/// What is wrong with the Mac, as the core finds it (`warnings` in `soroband_resources_json`).
struct Warning: Codable, Equatable {
    enum Kind: String, Codable, CaseIterable {
        case cpu, memory, disk

        /// The gauge whose list shows what is behind it.
        var measure: ResourceMeasure {
            switch self {
            case .cpu: .cpu
            case .memory: .memory
            case .disk: .disk
            }
        }
    }

    var kind: Kind
    /// Unix time it began.
    var since: Int64
    /// The app holding the CPU, with its cores' worth, or using the most memory, with its bytes.
    var app: Core.TopApps.App?
    /// Bytes free on the start-up disk.
    var free: UInt64?
    /// False for a problem that came back soon after its last notification.
    var notify: Bool

    /// Whether `other` is this problem, still going on.
    func isSame(as other: Warning) -> Bool {
        kind == other.kind && since == other.since && app?.id == other.app?.id
    }

    /// The peek's and the popover's line, and the notification's title.
    var title: String {
        switch kind {
        case .cpu: "\(app?.name ?? "An app") is using a lot of CPU"
        case .memory: "Memory is running low"
        case .disk: "The disk is nearly full"
        }
    }

    /// The notification's text, and the popover line's tooltip.
    func detail(now: Date) -> String {
        switch kind {
        case .cpu:
            let minutes = max(1, (Int64(now.timeIntervalSince1970) - since) / 60)
            return "About \(Format.cores(app?.value ?? 0)) cores for the last \(minutes) minutes."
        case .memory:
            guard let app else { return "Quitting an app you do not need frees some." }
            return "\(app.name) uses the most: \(Format.appMemory(UInt64(app.value)))."
        case .disk:
            return "\(Format.bytes(free ?? 0)) left. Click to see what takes up the space."
        }
    }
}

/// Follows the core's warnings in the menu bar process: a macOS notification when one is raised,
/// and what the peek says while it lasts. Reads nothing while nothing is wrong.
@MainActor
final class Warnings: NSObject {
    static let shared = Warnings()

    /// What is wrong now, the most urgent first.
    private(set) var current: [Warning] = []
    private var revision: UInt64 = 0

    /// Before the app has finished launching, so that a click on a notification from an earlier run,
    /// or one that launches Soroband, is heard. Asks for no permission.
    func start() {
        UNUserNotificationCenter.current().delegate = self
    }

    /// After each poll. `revision` is the gauges', which changes with the core's list.
    func polled(revision: UInt64, read: () -> [Warning] = { Core.resources?.warnings ?? [] }, send: (Warning) -> Void) {
        guard revision != self.revision else { return }
        self.revision = revision
        let before = current
        current = revision == 0 ? [] : read()
        for warning in current where warning.notify && !before.contains(where: warning.isSame) {
            send(warning)
        }
    }

    func polled(revision: UInt64) {
        polled(revision: revision, send: notify)
    }

    /// Sends the notification. The first one has macOS ask whether Soroband may, and is sent once
    /// allowed, if the problem is still there; a later one of the same kind takes its place in
    /// Notification Center.
    private func notify(_ warning: Warning) {
        let center = UNUserNotificationCenter.current()
        let id = warning.kind.rawValue
        Task {
            do {
                guard try await center.requestAuthorization(options: [.alert]) else {
                    NSLog("Soroband: the warning %@ was not shown: notifications are off for Soroband", id)
                    return
                }
                guard current.contains(where: warning.isSame) else { return }
                let content = UNMutableNotificationContent()
                content.title = warning.title
                content.body = warning.detail(now: .now)
                try await center.add(UNNotificationRequest(identifier: id, content: content, trigger: nil))
            } catch {
                NSLog("Soroband: the warning %@ was not shown: %@", id, error.localizedDescription)
            }
        }
    }
}

extension Warnings: @preconcurrency UNUserNotificationCenterDelegate {
    /// Shown as any other also while one of Soroband's windows is in front.
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async
        -> UNNotificationPresentationOptions
    {
        [.banner, .list]
    }

    /// A click opens the popover on what is behind the problem.
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        guard let kind = Warning.Kind(rawValue: response.notification.request.identifier) else { return }
        MenuBarController.shared.showPopover(PopoverSelection(measure: kind.measure))
    }
}
