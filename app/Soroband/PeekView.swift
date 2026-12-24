import AppKit

/// The peek's content in AppKit, so the menu bar process stays free of SwiftUI: a column per
/// resource with its gauge, a bar of the used share, and what uses the most of it, and under them
/// what is wrong, while something is.
@MainActor
enum PeekView {
    static func view(_ content: PeekContent) -> NSView {
        let columns = stack(content.readings.map(column), spacing: 16)
        columns.alignment = .top
        columns.distribution = .fillEqually
        columns.translatesAutoresizingMaskIntoConstraints = false
        let view = NSView()
        view.wantsLayer = true
        view.addSubview(columns)
        NSLayoutConstraint.activate([
            columns.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
            columns.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
            columns.topAnchor.constraint(equalTo: view.topAnchor, constant: 12),
        ])
        if let problem = content.problem {
            let sign = NSImageView(
                image: NSImage(systemSymbolName: "exclamationmark.triangle.fill", accessibilityDescription: "Warning")
                    ?? NSImage())
            sign.symbolConfiguration = .init(pointSize: 11, weight: .regular)
            sign.contentTintColor = .systemYellow
            let line = stack([sign, label(problem, size: 12, weight: .medium)], spacing: 6)
            line.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(line)
            NSLayoutConstraint.activate([
                line.leadingAnchor.constraint(equalTo: columns.leadingAnchor),
                line.trailingAnchor.constraint(lessThanOrEqualTo: columns.trailingAnchor),
                line.topAnchor.constraint(equalTo: columns.bottomAnchor, constant: 10),
            ])
        }
        return view
    }

    private static func column(_ reading: PeekContent.Reading) -> NSView {
        let bar = UsedBar(share: reading.gauge.usedShare ?? 0)
        let detail: NSView
        switch reading.detail {
        case .app(let id, let name, let used):
            let value = label(used, size: 11, weight: .medium)
            // A long name gives way to the number.
            value.setContentCompressionResistancePriority(.required, for: .horizontal)
            detail = stack([appIcon(forApp: id, size: 14), label(name, size: 11, alpha: 0.8), value], spacing: 5)
        case .text(let text): detail = label(text, size: 11, alpha: 0.8)
        case nil: detail = label(GaugeReading.unknown, size: 11, alpha: 0.5)
        }
        let column = stack(
            [
                label(reading.gauge.title, size: 11, alpha: 0.6),
                label(reading.gauge.value, size: 18, weight: .semibold), bar, detail,
            ], vertical: true, spacing: 4)
        column.setCustomSpacing(8, after: bar)
        bar.widthAnchor.constraint(equalTo: column.widthAnchor).isActive = true
        detail.widthAnchor.constraint(lessThanOrEqualTo: column.widthAnchor).isActive = true
        return column
    }

    private static func stack(_ views: [NSView], vertical: Bool = false, spacing: CGFloat) -> NSStackView {
        let stack = NSStackView(views: views)
        stack.orientation = vertical ? .vertical : .horizontal
        stack.alignment = vertical ? .leading : .centerY
        stack.spacing = spacing
        return stack
    }

    private static func label(_ text: String, size: CGFloat, weight: NSFont.Weight = .regular, alpha: CGFloat = 1)
        -> NSTextField
    {
        let field = NSTextField(labelWithString: text)
        field.font = .monospacedDigitSystemFont(ofSize: size, weight: weight)
        field.textColor = NSColor.white.withAlphaComponent(alpha)
        field.lineBreakMode = .byTruncatingTail
        field.maximumNumberOfLines = 1
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return field
    }

    /// The app's icon: its bundle's or tool's from the file system, a terminal for a tool known
    /// only by name, the gear for macOS & Services.
    private static func appIcon(forApp id: String, size: CGFloat) -> NSImageView {
        let image: NSImage
        if id.hasPrefix("/") {
            image = rasterized(NSWorkspace.shared.icon(forFile: id), size: size)
        } else if id.hasPrefix("process:") {
            image = NSImage(systemSymbolName: "terminal", accessibilityDescription: nil) ?? NSImage()
        } else {
            image = NSImage(systemSymbolName: "gearshape.2", accessibilityDescription: nil) ?? NSImage()
        }
        image.size = NSSize(width: size, height: size)
        let view = NSImageView(image: image)
        view.contentTintColor = .white
        view.imageScaling = .scaleProportionallyUpOrDown
        view.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            view.widthAnchor.constraint(equalToConstant: size), view.heightAnchor.constraint(equalToConstant: size),
        ])
        return view
    }

    /// `icon` drawn once into a bitmap `size` points square at 2x: a file's icon from
    /// `NSWorkspace` can decode its 1024-pixel image when an image view draws it, 4 MB that the
    /// menu bar process would keep after the peek closes.
    private static func rasterized(_ icon: NSImage, size: CGFloat) -> NSImage {
        let pixels = Int(size * 2)
        guard
            let bitmap = NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4,
                hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
        else { return icon }
        bitmap.size = NSSize(width: size, height: size)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        icon.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
        NSGraphicsContext.restoreGraphicsState()
        let image = NSImage(size: bitmap.size)
        image.addRepresentation(bitmap)
        return image
    }
}

/// A thin bar filled to the used share.
@MainActor
private final class UsedBar: NSView {
    private let fill = CALayer()
    private let share: CGFloat

    init(share: Double) {
        self.share = min(1, max(0, share))
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = NSColor.white.withAlphaComponent(0.18).cgColor
        layer?.cornerRadius = 1.5
        fill.backgroundColor = NSColor.white.withAlphaComponent(0.85).cgColor
        fill.cornerRadius = 1.5
        layer?.addSublayer(fill)
        translatesAutoresizingMaskIntoConstraints = false
        heightAnchor.constraint(equalToConstant: 3).isActive = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func layout() {
        super.layout()
        fill.frame = CGRect(x: 0, y: 0, width: bounds.width * share, height: bounds.height)
    }
}
