import AppKit
import SwiftUI

/// The popover under the menu bar item: a gauge each for CPU, memory and disk, the list behind
/// the one picked, and a footer with the network and the way to History (`docs/design.md`, UI).
struct PopoverView: View {
    let content: PopoverContent
    let resources: PopoverResources
    @Binding var selection: PopoverSelection
    var measureDisk: () -> Void = {}
    var openFullDiskAccess: () -> Void = {}
    /// Opens History on today's page of the picked resource.
    var openHistory: () -> Void = {}
    /// Opens History on the current network's month.
    var openNetwork: () -> Void = {}
    var allowLocation: () -> Void = {}
    var openSettings: () -> Void = {}
    var quit: () -> Void = {}
    /// The disk row that shows its folders.
    @State var openRow: String?

    /// The list's height, the same for every list so the popover keeps its size.
    private static let listHeight: CGFloat = 244

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if content.notice == .failed {
                NoticeView(notice: .failed)
            }
            if let problem = resources.problem {
                ProblemLine(problem: problem) { selection = PopoverSelection(measure: problem.kind.measure) }
                    // A resource turned off in Settings › Resources has no list to show.
                    .allowsHitTesting(resources.gauges.contains { $0.measure == problem.kind.measure })
            }
            if resources.gauges.isEmpty {
                Text("Every resource is turned off in Settings › Resources.")
                    .font(.callout).foregroundStyle(.secondary)
            } else {
                HStack(spacing: 8) {
                    ForEach(resources.gauges) { gauge in
                        GaugeCard(gauge: gauge, isPicked: gauge.measure == resources.selection.measure) {
                            selection.measure = gauge.measure
                        }
                    }
                }
                if resources.fallback {
                    FallbackNotice()
                }
                listHeader
                list.frame(height: Self.listHeight, alignment: .top)
            }
            Divider()
            footer
        }
        .padding(14)
        .frame(width: 360)
    }

    private var measure: ResourceMeasure { resources.selection.measure }

    private var listHeader: some View {
        HStack {
            if measure == .disk {
                Picker("Show", selection: $selection.activity) {
                    Text("Space").tag(false)
                    Text("Read and written").tag(true)
                }
                .pickerStyle(.segmented).labelsHidden().controlSize(.small).fixedSize()
            } else {
                Text(!selection.today ? "Using it now" : measure == .memory ? "Average today" : "Used today").font(
                    .system(size: 13, weight: .semibold))
            }
            Spacer()
            if resources.isOtherVolume {
                Text("Start-up disk").font(.caption).foregroundStyle(.secondary)
            }
            if resources.selection.list != .space {
                Picker("When", selection: $selection.today) {
                    Text("Now").tag(false)
                    Text("Today").tag(true)
                }
                .pickerStyle(.segmented).labelsHidden().controlSize(.small).fixedSize()
            }
        }
        .frame(height: 20)
    }

    @ViewBuilder private var list: some View {
        if case .setup(let fullAccess, let failed) = resources.space {
            DiskSetup(fullAccess: fullAccess, failed: failed, measure: measureDisk, openSettings: openFullDiskAccess)
        } else {
            VStack(alignment: .leading, spacing: 8) {
                if resources.isReading {
                    PlaceholderRows()
                } else if resources.rows.isEmpty {
                    Text(emptyText).font(.callout).foregroundStyle(.secondary)
                    Spacer(minLength: 0)
                } else {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 9) {
                            ForEach(resources.rows) { row in
                                ResourceRow(
                                    row: row, scale: resources.scale, color: measure.color, isOpen: openRow == row.id
                                ) {
                                    openRow = openRow == row.id ? nil : row.id
                                }
                            }
                        }
                        .padding(.trailing, 10)
                    }
                    // The scroll bar stands in the popover's margin.
                    .padding(.trailing, -10)
                    // Each list starts at its top.
                    .id(resources.selection)
                }
                if let system = resources.system { SystemLine(text: system) }
                switch resources.space {
                case .progress(let found, let used): DiskProgress(found: found, used: used)
                case .measured(let at, let access, let updating):
                    DiskAge(
                        at: at, access: access, updating: updating, measure: measureDisk,
                        openSettings: openFullDiskAccess)
                case .setup, nil: EmptyView()
                }
            }
        }
    }

    private var emptyText: String {
        switch resources.selection.list {
        case .now: return measure == .disk ? "Nothing is reading or writing." : "Nothing is using it."
        case .today, .space: return "Nothing read yet today."
        }
    }

    private var footer: some View {
        VStack(spacing: 6) {
            networkLine
            HStack(spacing: 6) {
                Button(action: openHistory) {
                    Text("History").font(.callout).fixedSize().padding(.horizontal, 9).frame(height: 26)
                }
                .buttonStyle(FooterButtonStyle())
                .keyboardShortcut("y")
                .help("Open History (⌘Y)")
                Spacer()
                Button(action: openSettings) { Image(systemName: "gearshape").frame(width: 28, height: 26) }
                    .buttonStyle(FooterButtonStyle())
                    .help("Settings")
                    .accessibilityLabel("Settings")
                Button(action: quit) { Image(systemName: "power").frame(width: 28, height: 26) }
                    .buttonStyle(FooterButtonStyle())
                    .help("Quit Soroband")
                    .accessibilityLabel("Quit Soroband")
            }
        }
    }

    /// The network and today's data on it, on a line of its own so a long name fits.
    private var networkLine: some View {
        HStack(spacing: 6) {
            Circle().fill(content.slot == nil ? .gray : NetworkColor.color(slot: content.slot))
                .frame(width: 7, height: 7)
            if content.asksForLocation {
                Button("Show name…", action: allowLocation)
                    .buttonStyle(.link).font(.callout).fixedSize()
                    .help("macOS shares a Wi‑Fi network's name only with Location access. Nothing leaves your Mac.")
            }
            if let notice = content.notice, notice != .failed {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange).font(.callout)
                    .help("\(notice.title). \(notice.detail)")
                    .accessibilityLabel(notice.title)
            }
            Button(action: openNetwork) {
                HStack(spacing: 6) {
                    if !content.asksForLocation {
                        Text(content.network).fontWeight(.medium).lineLimit(1).truncationMode(.middle)
                    }
                    Spacer(minLength: 8)
                    Text("\(Format.bytes(content.today)) today").monospacedDigit().foregroundStyle(.secondary)
                        .fixedSize()
                    Image(systemName: "chevron.right").font(.system(size: 9, weight: .semibold))
                        .foregroundStyle(.secondary)
                        .accessibilityHidden(true)
                }
                .font(.callout)
                .frame(height: 24)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .help("This network in History")
        }
    }
}

/// What is wrong with the Mac, while it lasts; a click lists what is behind it.
private struct ProblemLine: View {
    let problem: Warning
    let show: () -> Void

    var body: some View {
        Button(action: show) {
            HStack(spacing: 8) {
                WarningSign()
                Text(problem.title).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10).padding(.vertical, 7)
            .background(.orange.opacity(0.1), in: .rect(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.orange.opacity(0.3)))
            .contentShape(.rect(cornerRadius: 10))
        }
        .buttonStyle(.plain)
        .help(problem.detail(now: .now))
        .accessibilityHint("Shows what is behind it")
    }
}

private struct WarningSign: View {
    var body: some View {
        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            .accessibilityLabel("Warning")
    }
}

/// One gauge: its value in the resource's color, what it is of, and its last hour, or the used
/// share for one that hardly moves. Picking it lists what is behind it.
private struct GaugeCard: View {
    let gauge: PopoverResources.Gauge
    let isPicked: Bool
    let pick: () -> Void

    var body: some View {
        Button(action: pick) {
            VStack(alignment: .leading, spacing: 1) {
                Text(gauge.measure.label).font(.caption).foregroundStyle(.secondary)
                Text(gauge.value)
                    .font(.system(size: 19, weight: .semibold, design: .rounded)).monospacedDigit()
                    .foregroundStyle(gauge.measure.color)
                    .lineLimit(1).minimumScaleFactor(0.7)
                Text(gauge.caption).font(.system(size: 10.5)).foregroundStyle(.secondary)
                    .lineLimit(1).minimumScaleFactor(0.8)
                Group {
                    if gauge.measure == .disk {
                        ShareBar(share: gauge.usedShare ?? 0, color: gauge.measure.color).frame(height: 5)
                    } else {
                        Sparkline(shares: gauge.history, color: gauge.measure.color)
                            .help("The last hour")
                    }
                }
                .frame(height: 22)
                .padding(.top, 4)
            }
            .padding(9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.quinary, in: .rect(cornerRadius: 10))
            .overlay {
                RoundedRectangle(cornerRadius: 10)
                    .strokeBorder(isPicked ? gauge.measure.color : .clear, lineWidth: 1.5)
            }
            .contentShape(.rect(cornerRadius: 10))
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(gauge.measure.label)
        .accessibilityValue("\(gauge.value) \(gauge.caption)")
        .accessibilityAddTraits(isPicked ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, pick)
    }
}

/// Shares from 0 to 1 as a line over its area, broken where one is missing.
private struct Sparkline: View {
    let shares: [Double?]
    let color: Color

    var body: some View {
        Canvas { context, size in
            let step = size.width / CGFloat(max(shares.count - 1, 1))
            for run in shares.indices.split(whereSeparator: { shares[$0] == nil }) {
                let points = run.map { index in
                    CGPoint(
                        x: CGFloat(index) * step,
                        y: 1 + (size.height - 2) * (1 - CGFloat(min(1, max(0, shares[index] ?? 0)))))
                }
                guard let first = points.first, let last = points.last else { continue }
                var line = Path()
                line.addLines(points.count > 1 ? points : [first, CGPoint(x: first.x + 1, y: first.y)])
                var area = line
                area.addLine(to: CGPoint(x: last.x, y: size.height))
                area.addLine(to: CGPoint(x: first.x, y: size.height))
                context.fill(area, with: .color(color.opacity(0.18)))
                context.stroke(line, with: .color(color), lineWidth: 1.5)
            }
        }
        .accessibilityHidden(true)
    }
}

/// A bar filled to `share` of its width.
private struct ShareBar: View {
    let share: Double
    let color: Color

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(.quaternary.opacity(0.6))
                RoundedRectangle(cornerRadius: 2).fill(color)
                    .frame(width: max(2, geo.size.width * CGFloat(min(1, max(0, share)))))
            }
        }
    }
}

/// One app or folder in the list; a row with parts opens at a click.
private struct ResourceRow: View {
    let row: PopoverResources.Row
    let scale: UInt64
    let color: Color
    let isOpen: Bool
    let toggle: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            if row.parts.isEmpty {
                label
            } else {
                Button(action: toggle) { label.contentShape(.rect) }
                    .buttonStyle(.plain)
                    .accessibilityValue(isOpen ? "Open" : "Closed")
            }
            if isOpen {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(row.parts, id: \.path) { part in
                        Button {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(filePath: part.path)])
                        } label: {
                            HStack {
                                Text(part.name).lineLimit(1).truncationMode(.middle)
                                Spacer()
                                Text(Format.bytes(part.bytes)).monospacedDigit()
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .help("Show \(part.path) in Finder")
                    }
                }
                .font(.caption).foregroundStyle(.secondary)
                .padding(.leading, 34)
            }
        }
    }

    private var label: some View {
        HStack(spacing: 10) {
            RowIcon(icon: row.icon, tiled: true).frame(width: 24, height: 24)
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline, spacing: 5) {
                    Text(row.title).lineLimit(1).truncationMode(.middle)
                    if row.isWarned { WarningSign().font(.caption) }
                    if !row.parts.isEmpty {
                        Image(systemName: isOpen ? "chevron.down" : "chevron.right")
                            .font(.system(size: 8, weight: .semibold)).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Text(row.text).monospacedDigit().foregroundStyle(.secondary).fixedSize()
                }
                .font(.callout)
                ShareBar(share: Double(row.value) / Double(max(scale, 1)), color: color).frame(height: 4)
            }
        }
    }
}

/// The list while it is read: rows in the shape of `ResourceRow`, fading in and out.
private struct PlaceholderRows: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var isDimmed = false

    /// Name widths, uneven as names are.
    private static let names: [CGFloat] = [96, 132, 74, 112, 88, 124]

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            ForEach(Self.names.indices, id: \.self) { index in
                HStack(spacing: 10) {
                    RoundedRectangle(cornerRadius: 6).frame(width: 24, height: 24)
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Capsule().frame(width: Self.names[index], height: 8)
                            Spacer()
                            Capsule().frame(width: 34, height: 8)
                        }
                        Capsule().frame(height: 4)
                    }
                }
                // Fainter down the list, which has no known end yet.
                .opacity(1 - Double(index) * 0.14)
            }
            Spacer(minLength: 0)
        }
        .foregroundStyle(.quaternary)
        // On the opacity alone: the popover lays out as this appears, which must not repeat with it.
        .animation(.easeInOut(duration: 0.8).repeatForever(autoreverses: true)) {
            $0.opacity(isDimmed ? 0.45 : 1)
        }
        .onAppear { isDimmed = !reduceMotion }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Reading…")
    }
}

/// What macOS itself uses, under the apps.
private struct SystemLine: View {
    let text: String

    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: "gearshape.2")
            Text("macOS itself")
            Spacer()
            Text(text).monospacedDigit()
        }
        .font(.caption).foregroundStyle(.secondary)
        .help("The window server, Spotlight, backups and the rest of macOS.")
        .accessibilityElement(children: .combine)
    }
}

/// The disk before its first walk: what measuring takes, and the access it is better with.
private struct DiskSetup: View {
    let fullAccess: Bool
    let failed: Bool
    let measure: () -> Void
    let openSettings: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if failed {
                Label("The disk could not be measured. Try again.", systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.orange)
            } else {
                Text("See what takes up the disk").font(.system(size: 13, weight: .semibold))
            }
            Text(
                "Soroband reads the size of every folder once, in the background, when nothing else needs the Mac. That can take 10 minutes or more, and starts over if you quit Soroband. After that, bringing it up to date takes seconds."
            )
            .fixedSize(horizontal: false, vertical: true)
            if fullAccess {
                Button("Measure the Disk", action: measure).buttonStyle(.borderedProminent)
            } else {
                Text(
                    "With Full Disk Access it also counts Documents, Photos and other apps’ data. It reads sizes, never what is in a file, and nothing leaves your Mac. macOS may ask to quit and reopen Soroband."
                )
                .fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button("Allow Full Disk Access…", action: openSettings).buttonStyle(.borderedProminent)
                    Button("Measure Without It", action: measure)
                }
            }
        }
        .font(.callout)
        .controlSize(.regular)
    }
}

/// How far the first walk has come.
private struct DiskProgress: View {
    let found: UInt64
    let used: UInt64

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            ProgressView(value: Double(min(found, used)), total: Double(max(used, 1)))
            Text("Measuring: \(Format.bytes(found)) of \(Format.bytes(used)) so far. You can close this.")
                .font(.caption).monospacedDigit().foregroundStyle(.secondary)
        }
    }
}

/// When the disk was last measured, and what was left out.
private struct DiskAge: View {
    let at: Date
    let access: PopoverResources.Access
    let updating: Bool
    let measure: () -> Void
    let openSettings: () -> Void

    var body: some View {
        HStack(spacing: 5) {
            Text(updating ? "Updating…" : "Measured \(at.formatted(.relative(presentation: .named)))")
                .foregroundStyle(.secondary)
            Spacer()
            if access == .missing {
                Button("Count protected folders too…", action: openSettings).buttonStyle(.link)
                    .help("Documents, Photos and other apps’ data are left out without Full Disk Access.")
            } else if !updating {
                Button(access == .given ? "Count protected folders now" : "Measure again", action: measure)
                    .buttonStyle(.link)
            }
        }
        .font(.caption)
    }
}

/// The resource read falls back to the user's own processes (M8's fallback).
struct FallbackNotice: View {
    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "person.crop.circle.badge.exclamationmark").foregroundStyle(.yellow)
            VStack(alignment: .leading, spacing: 2) {
                Text("Your processes only").font(.caption.weight(.semibold))
                Text(
                    "macOS did not allow Soroband to read every app’s resources, so apps run as root or by other users are left out. Details in Settings › Resources."
                )
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(.yellow.opacity(0.1), in: .rect(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.yellow.opacity(0.35)))
    }
}

extension ResourceMeasure {
    /// One color per resource in every view (`docs/mockups/resources.html`), a shade deeper in
    /// light mode so it reads on white.
    var color: Color {
        switch self {
        case .cpu: Color(light: 0xE8691F, dark: 0xFF8A3D)
        case .memory: Color(light: 0x8A5CE6, dark: 0xB58CFF)
        case .disk: Color(light: 0x13A39B, dark: 0x3FD0C9)
        case .energy: Color(light: 0xC2920A, dark: 0xF5C542)
        }
    }
}

/// A rounded tile that lights up under the pointer, for the footer's buttons.
private struct FooterButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Hovering { hovered in
            configuration.label
                .contentShape(.rect(cornerRadius: 10))
                .background(
                    .quaternary.opacity(configuration.isPressed ? 1 : hovered ? 0.8 : 0.45), in: .rect(cornerRadius: 10)
                )
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.separator.opacity(0.6)))
        }
    }
}

private struct Hovering<Content: View>: View {
    @ViewBuilder let content: (Bool) -> Content
    @State private var hovered = false

    var body: some View {
        content(hovered).onHover { hovered = $0 }
    }
}

private struct NoticeView: View {
    let notice: PopoverContent.Notice

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            VStack(alignment: .leading, spacing: 2) {
                Text(notice.title).font(.caption.weight(.semibold))
                Text(notice.detail).font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(.orange.opacity(0.1), in: .rect(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.orange.opacity(0.3)))
    }
}

extension PopoverContent.Notice {
    var title: String {
        switch self {
        case .perAppOff: "Counting totals only"
        case .degraded: "Per-app counts look low"
        case .overcount: "Per-app counts exceed the network"
        case .failed: "Not counting"
        }
    }

    var detail: String {
        switch self {
        case .perAppOff:
            "This macOS version reports connections in a layout Soroband does not know yet, so only the network's totals are counted."
        case .degraded:
            "Apps and local-network traffic came to less than 85% of what crossed the network."
        case .overcount:
            "Apps and local-network traffic came to more than what crossed the network. The per-app numbers may be wrong."
        case .failed:
            "The meter stopped, or the usage database could not be opened. Quit and reopen Soroband."
        }
    }
}

/// A horizontal bar split into colored segments with a 2 pt gap between them.
struct SegmentedBar: View {
    let segments: [PopoverContent.Segment]
    let scale: UInt64

    var body: some View {
        GeometryReader { geo in
            let visible = segments.filter { $0.bytes > 0 }
            let gaps = CGFloat(max(0, visible.count - 1)) * 2
            let width = max(0, geo.size.width - gaps)
            ZStack(alignment: .leading) {
                Capsule().fill(.quaternary.opacity(0.6))
                HStack(spacing: 2) {
                    ForEach(visible.indices, id: \.self) { i in
                        RoundedRectangle(cornerRadius: 2)
                            .fill(NetworkColor.color(slot: visible[i].slot))
                            .frame(width: max(2, width * CGFloat(visible[i].bytes) / CGFloat(max(scale, 1))))
                    }
                }
            }
        }
    }
}

/// An app's icon, or a symbol for what has none. `tiled` sets symbols on a rounded tile the size
/// of an app icon, tinted with the network's color for a network.
struct RowIcon: View {
    let icon: PopoverContent.Icon
    var tiled = false

    var body: some View {
        switch icon {
        case .file(let path):
            Image(nsImage: AppIcons.icon(forPath: path)).resizable()
        case .services:
            symbol("gearshape.2", tint: .secondary)
        case .tool:
            symbol("terminal", tint: .secondary)
        case .overhead:
            symbol("ellipsis", tint: .secondary)
        case .network(let kind, let slot):
            symbol(
                kind?.symbol ?? unknownNetworkSymbol, tint: kind == nil ? .secondary : NetworkColor.color(slot: slot))
        }
    }

    @ViewBuilder
    private func symbol(_ name: String, tint: Color) -> some View {
        if tiled {
            Image(systemName: name)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(tint)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(tint.opacity(0.16), in: .rect(cornerRadius: 6))
        } else {
            Image(systemName: name).foregroundStyle(tint)
        }
    }
}

/// App icons, loaded when first shown, at 24 pt, and kept by path while the popover is open.
@MainActor
enum AppIcons {
    private static var cache: [String: NSImage] = [:]
    /// Where an icon comes from; snapshot tests draw their own, so the Mac's apps cannot change them.
    static var load: (String) -> NSImage = { NSWorkspace.shared.icon(forFile: $0) }

    static func clear() {
        cache.removeAll()
    }

    static func icon(forPath path: String) -> NSImage {
        if let icon = cache[path] { return icon }
        let icon = load(path)
        icon.size = NSSize(width: 24, height: 24)
        cache[path] = icon
        return icon
    }
}
