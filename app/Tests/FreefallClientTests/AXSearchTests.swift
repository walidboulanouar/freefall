import AppKit
import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

@Suite struct AXSearchTests {
    @Test func targetSetButNotFoundReadsNoApp() {
        // Whatever app is frontmost, a missing target never falls back to it.
        let missing = "freefall-no-such-app-\(UUID().uuidString)"
        #expect(AXSearch.app(target: missing) == nil)
        let m = Mapping(shotW: 1280, shotH: 831, display: DisplayGeometry(id: 1, x: 0, y: 0, widthPt: 1512, heightPt: 982, scale: 2))
        let (name, els) = AXSearch.elements(of: AXSearch.app(target: missing), mapping: m)
        #expect(name == nil && els.isEmpty)
        #expect(AXSearch.windowRects(of: AXSearch.app(target: missing), mapping: m).isEmpty)
    }

    @Test func boundTargetThatExitedReadsNoApp() throws {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/sleep")
        p.arguments = ["5"]
        try p.run()
        let id = try #require(ProcessIdentity.of(p.processIdentifier))
        // A command-line process is no NSRunningApplication, so nil is fine
        // here; it must never be some other process.
        let alive = AXSearch.app(target: "sleep", bound: id)
        #expect(alive == nil || alive?.processIdentifier == p.processIdentifier)
        p.terminate()
        p.waitUntilExit()
        #expect(AXSearch.app(target: "sleep", bound: id) == nil)  // never another process, never the frontmost app
    }

    @Test func boundTargetWinsOverName() throws {
        let me = ProcessInfo.processInfo.processIdentifier
        let id = try #require(ProcessIdentity.of(me))
        // The name points at Finder; only the bound instance (or nothing, as
        // the test runner is no GUI app) may be read, never Finder.
        let a = AXSearch.app(target: "Finder", bound: id)
        #expect(a == nil || a?.processIdentifier == me)
        #expect(a?.bundleIdentifier != "com.apple.finder")
    }

    @Test func stateReportsNoOtherFrontmostAppWhileATargetIsSet() {
        #expect(ClientSession.reportedFrontmost(name: "Mail", pid: 10, hasTarget: true, targetPID: 20) == nil)
        #expect(ClientSession.reportedFrontmost(name: "Mail", pid: 10, hasTarget: true, targetPID: nil) == nil)
        #expect(ClientSession.reportedFrontmost(name: "FixtureApp", pid: 20, hasTarget: true, targetPID: 20) == "FixtureApp")
        #expect(ClientSession.reportedFrontmost(name: "Mail", pid: 10, hasTarget: false, targetPID: nil) == "Mail")
    }

    /// In Background mode keys go to the app last acted on.
    /// The bundle id is sent only while that app is the one in front.
    @Test func theBundleIdIsSentOnlyWhileKeysGoToTheAppInFront() {
        let notes = "com.apple.Notes"
        #expect(ClientSession.reportedBundle(notes, frontPID: 10, keysPID: 10) == notes)
        #expect(ClientSession.reportedBundle(notes, frontPID: 10, keysPID: 20) == nil)  // keys go to a chat app behind
        #expect(ClientSession.reportedBundle(notes, frontPID: 10, keysPID: nil) == nil)
        #expect(ClientSession.reportedBundle(notes, frontPID: nil, keysPID: 10) == nil)
        #expect(ClientSession.reportedBundle(nil, frontPID: 10, keysPID: 10) == nil)
        #expect(ClientSession.reportedBundle(String(repeating: "a", count: 256), frontPID: 10, keysPID: 10) == nil)
        #expect(ClientSession.reportedBundle(String(repeating: "a", count: 255), frontPID: 10, keysPID: 10) != nil)
    }

    @Test func aSearchFieldIsReportedByItsSubroleNeverByItsLabel() {
        #expect(AXSearch.reportedRole(role: "AXTextField", subrole: "AXSearchField") == "AXSearchField")
        #expect(AXSearch.reportedRole(role: "AXTextField", subrole: "") == "AXTextField")
        #expect(AXSearch.reportedRole(role: "AXTextArea", subrole: "AXSearchField") == "AXTextArea")
        #expect(AXSearch.reportedRole(role: "AXButton", subrole: "AXSearchField") == "AXButton")
    }

    @Test func secureFieldsAreNeverListed() {
        #expect(AXSearch.isSecure(role: "AXTextField", subrole: "AXSecureTextField"))
        #expect(AXSearch.isSecure(role: "AXSecureTextField", subrole: ""))
        #expect(!AXSearch.isSecure(role: "AXTextField", subrole: ""))
    }

    /// Answers `NodeRead` from a dictionary and records each round trip.
    private func read(_ node: [String: Any], listed: Bool = true) -> (AXSearch.NodeRead, [[String]]) {
        var trips: [[String]] = []
        let r = AXSearch.NodeRead(listed: { role, _ in listed && AXSearch.roles.contains(role) }) { names in
            trips.append(names)
            return names.map { node[$0].map { $0 as CFTypeRef } }
        }
        return (r, trips)
    }

    private func node(_ role: String, _ more: [String: Any] = [:]) -> [String: Any] {
        var p = CGPoint(x: 10, y: 20), s = CGSize(width: 200, height: 30)
        return [kAXRoleAttribute: role, kAXPositionAttribute: AXValueCreate(.cgPoint, &p)!, kAXSizeAttribute: AXValueCreate(.cgSize, &s)!]
            .merging(more) { _, b in b }
    }

    private func failure(_ e: AXError) -> AXValue {
        var e = e
        return AXValueCreate(.axError, &e)!
    }

    private let firstTrip = [kAXRoleAttribute, kAXSubroleAttribute, kAXPositionAttribute, kAXSizeAttribute]

    /// Also a text field whose subrole could not be read: it may be one.
    @Test func theWalkNeverAsksAPasswordFieldForText() {
        let typed: [String: Any] = [kAXTitleAttribute: "Password", kAXValueAttribute: "hunter2"]
        for n in [node("AXTextField", [kAXSubroleAttribute: "AXSecureTextField"]), node("AXSecureTextField"),
                  node("AXTextField", [kAXSubroleAttribute: failure(.cannotComplete)])] {
            let (r, trips) = read(n.merging(typed) { a, _ in a })
            #expect(trips == [firstTrip] && r.secure)
            #expect(r.frame == CGRect(x: 10, y: 20, width: 200, height: 30))
            #expect(r.title.isEmpty && r.value.isEmpty)
        }
        for e in [AXError.noValue, .attributeUnsupported] {  // a plain field has no subrole
            let (r, _) = read(node("AXTextField", [kAXSubroleAttribute: failure(e), kAXValueAttribute: "Ada"]))
            #expect(!r.secure && r.value == "Ada")
        }
    }

    @Test func anElementIsReadInTwoRoundTrips() {
        let child = AXUIElementCreateApplication(getpid())
        let (r, trips) = read(node("AXCheckBox", [
            kAXTitleAttribute: "Wi-Fi", kAXDescriptionAttribute: "Network", kAXIdentifierAttribute: "wifi", "AXPlaceholderValue": "none",
            kAXHelpAttribute: "Turns Wi-Fi on", kAXValueAttribute: 1, kAXEnabledAttribute: false, kAXChildrenAttribute: [child],
        ]))
        #expect(trips.count == 2)
        #expect([r.title, r.label, r.id, r.placeholder, r.help, r.value] == ["Wi-Fi", "Network", "wifi", "none", "Turns Wi-Fi on", "1"])
        #expect(!r.enabled && r.children.count == 1 && CFEqual(r.children[0].element, child))
    }

    @Test func anElementThatIsNotListedIsNotAskedForAValue() {
        for (n, listed) in [(node("AXGroup", [kAXValueAttribute: "text"]), true), (node("AXTextArea", [kAXValueAttribute: "text"]), false)] {
            let (r, trips) = read(n, listed: listed)
            #expect(trips.count == 2 && !trips.joined().contains(kAXValueAttribute) && r.value.isEmpty)
        }
    }

    @Test func anAttributeThatFailedReadsAsNothing() {
        let bad = failure(.cannotComplete)
        let (r, _) = read([kAXRoleAttribute: "AXButton", kAXPositionAttribute: bad, kAXSizeAttribute: bad, kAXTitleAttribute: bad,
                           kAXChildrenAttribute: bad])
        #expect(r.frame == nil && r.title.isEmpty && r.children.isEmpty && r.enabled)
    }

    /// A process that is gone is asked once, never once per attribute.
    @Test func aDeadProcessReadsAsNothing() {
        #expect(AXNode.application(pid: 999_999).attrs(firstTrip).allSatisfy { $0 == nil })
    }
}
