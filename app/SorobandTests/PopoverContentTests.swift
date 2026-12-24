import Foundation
import Testing

@testable import Soroband

/// The popover's network line: Home (Wi‑Fi, first seen) and iPhone (hotspot).
struct PopoverContentTests {
    let home = Network(id: 1, key: "wifi:Home", name: "Home", kind: .wifi)
    let registry = [
        RegisteredNetwork(id: 1, key: "wifi:Home", name: "Home", kind: .wifi, lastUsed: 1_793_098_800),
        RegisteredNetwork(id: 2, key: "wifi:iPhone", name: "iPhone", kind: .hotspot, lastUsed: 1_793_095_200),
    ]

    /// 640 bytes crossed this network's interfaces today; 780 crossed every network's.
    var status: EngineStatus {
        EngineStatus(
            networkID: 1, todayNetworkApps: ByteCounts(rx: 480, tx: 20),
            todayNetworkInterfaces: ByteCounts(rx: 600, tx: 40), todayInterfaces: ByteCounts(rx: 730, tx: 50))
    }

    @Test func theLineShowsTodayOnThisNetworkAsCrossedItsInterfaces() {
        let content = PopoverContent.make(status: status, registry: registry, current: home)
        #expect(content == PopoverContent(network: "Home", slot: 0, today: 640))
    }

    @Test func aPickedColorReplacesTheColorOfTheNetworksPlace() throws {
        var registry = registry
        registry[0].color = 3
        #expect(PopoverContent.make(status: status, registry: registry, current: home).slot == 3)
        let decoded = try JSONDecoder().decode(
            [RegisteredNetwork].self,
            from: Data(#"[{"id":1,"key":"wifi:Home","name":"Home","kind":"wifi","last_used":null,"color":4}]"#.utf8))
        #expect(decoded[0].color == 4)
        #expect(NetworkColor.slot(for: decoded[0], index: 0) == 4)
        #expect(NetworkColor.slot(for: RegisteredNetwork.unpicked(decoded[0]), index: 0) == 0)
    }

    @Test func noIdentifiedNetworkShowsUnknown() {
        let content = PopoverContent.make(status: status, registry: registry, current: nil)
        #expect(content.network == "Unknown network")
        #expect(content.slot == nil)
    }

    @Test func engineProblemsShowANotice() {
        let notice = { (status: EngineStatus) in
            PopoverContent.make(status: status, registry: registry, current: home).notice
        }
        #expect(notice(status) == nil)
        #expect(notice(EngineStatus(state: .interfaceOnly)) == .perAppOff)
        #expect(notice(EngineStatus(state: .failed)) == .failed)
        #expect(notice(EngineStatus(check: .degraded)) == .degraded)
        #expect(notice(EngineStatus(check: .overcount)) == .overcount)
        // On interface totals the check has nothing to judge; that notice wins.
        #expect(notice(EngineStatus(state: .interfaceOnly, check: .degraded)) == .perAppOff)
    }

    @Test func overheadTotalIsTheDifferenceOfTheTotalsWhicheverDirectionIsShort() {
        // An upload: 100 + 500 crossed, apps credited 150 + 0. Received is 50 over, so the gap
        // is 600 - 150 = 450, all of it sent.
        #expect(ByteCounts(rx: 100, tx: 500).gap(minus: ByteCounts(rx: 150, tx: 0)) == ByteCounts(rx: 0, tx: 450))
        #expect(ByteCounts(rx: 500, tx: 100).gap(minus: ByteCounts(rx: 0, tx: 150)) == ByteCounts(rx: 450, tx: 0))
        #expect(ByteCounts(rx: 100, tx: 10).gap(minus: ByteCounts(rx: 200, tx: 20)) == .zero)
    }

    @Test func appIconsFollowTheCoresAppIdentities() {
        #expect(PopoverContent.icon(forApp: "/Applications/Safari.app") == .file("/Applications/Safari.app"))
        #expect(PopoverContent.icon(forApp: "/usr/bin/curl") == .file("/usr/bin/curl"))
        #expect(PopoverContent.icon(forApp: "macOS & Services") == .services)
        #expect(PopoverContent.icon(forApp: "process:curl") == .tool)
    }

    /// Wi‑Fi known by its router is named "Wi-Fi" until Location access is allowed; the popover
    /// offers it only then, not on a named Wi‑Fi nor on a wired network known by its router.
    @Test func asksForLocationOnlyOnWifiKnownByItsRouter() {
        let byRouter = Network(id: 1, key: "wifi-router:2:0:0:1:2:3", name: "Wi-Fi", kind: .wifi)
        let dock = Network(id: 1, key: "ethernet:0:11:22:33:44:55", name: "Ethernet", kind: .ethernet)
        let asks = { (current: Network?, allowed: Bool) in
            PopoverContent.make(status: status, registry: registry, current: current, locationAllowed: allowed)
                .asksForLocation
        }
        #expect(asks(byRouter, false))
        #expect(!asks(byRouter, true))
        #expect(!asks(home, false))
        #expect(!asks(dock, false))
        #expect(!asks(nil, false))
    }
}
