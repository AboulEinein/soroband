import AppKit
import SwiftUI

/// The first-run window: what Soroband shows, and where it is. It asks for no permission; each is
/// asked for where it is first of use.
enum Onboarding {
    static let shownKey = "onboardingShown"

    /// Shown once, and remembered only once the user closed the window: a window macOS kept behind
    /// other apps at launch shows again at the next one. The UI process shows it.
    @MainActor
    static func showIfNeeded(
        defaults: UserDefaults = .standard,
        show: () -> Void = { UIProcess.shared.send(.showOnboarding(activates: true)) }
    ) {
        if !defaults.bool(forKey: shownKey) { show() }
    }
}

@MainActor
final class OnboardingWindow: NSObject, NSWindowDelegate {
    static let shared = OnboardingWindow()

    private(set) var window: NSWindow?

    /// - `aboveOtherApps`: at launch macOS may refuse to activate the app (the user is busy in
    ///   another), which would leave the window behind theirs, unseen.
    /// - `activates`: false for a Debug URL command, which never takes the keyboard.
    func show(aboveOtherApps: Bool = false, activates: Bool) {
        if window == nil {
            let window = NSWindow(
                contentViewController: NSHostingController(
                    rootView: OnboardingView { [weak self] in self?.close() }.themed()))
            window.title = "Welcome to Soroband"
            window.styleMask = [.titled, .closable]
            window.isReleasedWhenClosed = false
            window.delegate = self
            window.center()
            self.window = window
        }
        if let window { bringForward(window, activates: activates) }
        if aboveOtherApps {
            window?.level = .floating
            window?.orderFrontRegardless()
        }
        UIHost.windowsChanged()
    }

    func close() {
        window?.close()
    }

    func windowWillClose(_ notification: Notification) {
        UserDefaults.standard.set(true, forKey: Onboarding.shownKey)
        window = nil
        UIHost.windowsChanged()
    }
}

struct OnboardingView: View {
    let done: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 12) {
                Image(MenuBarDisplay.glyphName)
                    .renderingMode(.template).resizable().scaledToFit()
                    .frame(width: 24, height: 24)
                    .foregroundStyle(.white)
                    .frame(width: 44, height: 44)
                    .background(.tint, in: .rect(cornerRadius: 10))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text("See what your Mac is busy with").font(.headline)
                    Text("Soroband lives in the menu bar. Click its icon to open it.")
                        .foregroundStyle(.secondary)
                }
            }
            VStack(alignment: .leading, spacing: 12) {
                point("cpu", ResourceMeasure.cpu.color, "CPU and memory", "Which apps use the most, now and today.")
                point("internaldrive", ResourceMeasure.disk.color, "Disk", "Which apps and folders take up the space.")
                point(
                    "bell", .orange, "Warnings",
                    "A notification when an app holds the CPU, memory runs low or the disk is nearly full.")
            }
            Text("It keeps the history too, and counts each app's internet data. Nothing leaves your Mac.")
                .font(.callout).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                Spacer()
                Button("Get Started", action: done).keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 440)
    }

    private func point(_ symbol: String, _ color: Color, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: symbol).font(.system(size: 16, weight: .medium)).foregroundStyle(color)
                .frame(width: 44)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).fontWeight(.medium)
                Text(detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
