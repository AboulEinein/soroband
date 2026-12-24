import Foundation

/// The island's settings, as the core's schema holds them (`island_*` in `settings.rs`). The
/// menu bar process reads them; the UI process gets them in its snapshot and sends changes back.
struct IslandSettings: Codable, Equatable {
    enum Style: String, Codable, CaseIterable {
        /// Covers the menu bar beside the notch while the peek is open.
        case seamless
        /// Stays notch-wide inside the menu bar and widens only below it.
        case clear
    }

    var enabled = false
    var style = Style.seamless

    static let enabledKey = "island"
    static let styleKey = "island_style"

    /// The settings as `value(key)` gives them (`Core.setting`); a missing or unreadable value
    /// keeps its default.
    init(value: (String) -> String?) {
        enabled = value(Self.enabledKey).map { $0 == "on" } ?? enabled
        style = value(Self.styleKey).flatMap(Style.init(rawValue:)) ?? style
    }

    init() {}

    /// The value of `key` as the core stores it.
    func value(for key: String) -> String? {
        switch key {
        case Self.enabledKey: enabled ? "on" : "off"
        case Self.styleKey: style.rawValue
        default: nil
        }
    }

    /// These settings with `key` set to `value`.
    func setting(_ key: String, to value: String) -> IslandSettings {
        IslandSettings { $0 == key ? value : self.value(for: $0) }
    }
}
