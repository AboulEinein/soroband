import Foundation
import Testing

@testable import Soroband

@MainActor
struct OnboardingTests {
    /// A window macOS kept behind other apps was not seen: it comes back until the user closes it.
    @Test func theWelcomeWindowShowsUntilItWasClosedOnce() throws {
        let suite = "onboarding-\(UUID())"
        let defaults = try #require(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        var shown = 0
        Onboarding.showIfNeeded(defaults: defaults) { shown += 1 }
        Onboarding.showIfNeeded(defaults: defaults) { shown += 1 }
        #expect(shown == 2)
        defaults.set(true, forKey: Onboarding.shownKey)
        Onboarding.showIfNeeded(defaults: defaults) { shown += 1 }
        #expect(shown == 2)
    }
}
