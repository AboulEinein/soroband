import SwiftUI

/// Settings › Island, in the UI process: the switch and the style. Every change goes to the
/// core's settings at once (`Usage.setSetting`), as `soroband config set` would.
struct IslandSettingsView: View {
    let settings: IslandSettings
    /// Whether the peek has a resource to show (`ResourceSettings`).
    let hasReadings: Bool
    let set: (String, String) -> Void

    var body: some View {
        SettingsPage(
            title: "Island",
            subtitle:
                "CPU, memory and disk at the notch, also when the menu bar item is hidden. Needs a display with a notch."
        ) {
            SettingsSection {
                SettingsCard {
                    SettingsRow(
                        title: "Peek when the pointer rests on the notch",
                        detail: hasReadings
                            ? "Names the app using the most CPU and memory. Nothing opens by itself."
                            : "Nothing to show: CPU, memory and disk are off in Settings › Resources."
                    ) {
                        Toggle(
                            "Peek when the pointer rests on the notch",
                            isOn: Binding(
                                get: { settings.enabled }, set: { set(IslandSettings.enabledKey, $0 ? "on" : "off") })
                        )
                        .toggleStyle(.switch).labelsHidden()
                    }
                    Divider().padding(.leading, 14)
                    SettingsRow(title: "Style", detail: styleNote) {
                        Picker(
                            "Style",
                            selection: Binding(
                                get: { settings.style.rawValue }, set: { set(IslandSettings.styleKey, $0) })
                        ) {
                            Text("Seamless").tag(IslandSettings.Style.seamless.rawValue)
                            Text("Keep menu bar clear").tag(IslandSettings.Style.clear.rawValue)
                        }
                        .labelsHidden().pickerStyle(.segmented).fixedSize()
                    }
                    .disabled(!settings.enabled)
                }
            }
        }
    }

    private var styleNote: String {
        settings.style == .seamless
            ? "Covers the menu bar beside the notch while the peek is open."
            : "Stays notch-wide in the menu bar and widens only below it."
    }
}
