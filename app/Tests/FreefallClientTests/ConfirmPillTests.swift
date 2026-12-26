import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import Testing

@testable import FreefallClient
import FreefallCore

/// The confirmation pill never says yes on its own: Now has no Return shortcut,
/// ignores the first second, ignores input Freefall posted (tagged, or while
/// the executor acts), takes a click or key only after the user's pointer has
/// rested on the pill 0.8 s, and every approval is logged with its source. No
/// event is posted: CGEvents are built only to read their fields.
@Suite struct ConfirmPillTests {
    final class Box: @unchecked Sendable {
        var t = 100.0
        var injected: String?
        var answers: [(String, Bool)] = []
        var log: [String] = []
    }

    func model() -> (BuddyModel, Box) {
        let m = BuddyModel()
        let b = Box()
        m.clock = { b.t }
        m.injectedReason = { b.injected }
        m.onConfirm = { id, ok in b.answers.append((id, ok)) }
        m.onLog = { b.log.append($0) }
        m.requestConfirm(id: "c1", summary: "Press Send", countdown: 10)
        return (m, b)
    }

    /// The user's pointer arrives on the pill at `at` and stays there.
    func rest(_ m: BuddyModel, _ b: Box, at t: Double) {
        b.t = t
        m.hoverConfirm(true)
    }

    @Test func nowIgnoresTheFirstSecond() {
        let (m, b) = model()
        rest(m, b, at: 100)  // resting on it from the start
        b.t = 100.9
        m.answerConfirm(true, source: .click)
        #expect(m.confirm != nil && b.answers.isEmpty)  // still waiting for the user
        #expect(b.log == ["confirmation c1: approval by click ignored: it came less than 1.0 s after the pill appeared"])
        b.t = 101
        m.answerConfirm(true, source: .click)
        #expect(m.confirm == nil && b.answers.count == 1 && b.answers[0] == ("c1", true))
    }

    @Test func inputFreefallPostedNeverApproves() {
        for reason in ["the event was posted by Freefall", "Freefall was posting input"] {
            let (m, b) = model()
            b.t = 105
            b.injected = reason
            for source in [BuddyModel.ConfirmSource.click, .key, .accessibility, .program] {
                m.answerConfirm(true, source: source)
            }
            #expect(m.confirm != nil && b.answers.isEmpty)
            #expect(b.log.count == 4 && b.log.allSatisfy { $0.hasSuffix("ignored: \(reason)") })
            // A "no" always counts, whatever sent it.
            m.answerConfirm(false, source: .key)
            #expect(m.confirm == nil && b.answers.count == 1 && b.answers[0] == ("c1", false))
        }
    }

    @Test func everyApprovalIsLoggedWithItsSource() {
        for (source, words) in [(BuddyModel.ConfirmSource.click, "click"), (.key, "key"),
                                (.accessibility, "accessibility action")] {
            let (m, b) = model()
            rest(m, b, at: 100)
            b.t = 101
            m.answerConfirm(true, source: source)
            #expect(b.log == ["confirmation c1 approved (\(words))"])
            #expect(b.answers.count == 1 && b.answers[0].1)
        }
        // A cancel is not an approval: nothing to log.
        let (m, b) = model()
        m.answerConfirm(false)
        #expect(b.log.isEmpty)
    }

    // MARK: The pointer rests on the pill before a click counts

    /// #366 on FixtureApp: the pill stops just below the pointer, and a
    /// trackpad click on its way to the window underneath landed on Now 1.6 s
    /// after the pill appeared and typed a risky line nobody approved.
    @Test func aClickOnItsWayThroughNeverApproves() {
        let (m, b) = model()
        b.t = 101.6
        m.answerConfirm(true, source: .click)  // the pointer never rested on the pill
        rest(m, b, at: 101.6)
        b.t = 101.9
        m.answerConfirm(true, source: .click)  // crossed onto it 0.3 s ago
        m.answerConfirm(true, source: .key)
        #expect(m.confirm != nil && b.answers.isEmpty)
        #expect(b.log == [
            "confirmation c1: approval by click ignored: the pointer was not resting on the pill",
            "confirmation c1: approval by click ignored: the pointer rested on the pill less than 0.8 s",
            "confirmation c1: approval by key ignored: the pointer rested on the pill less than 0.8 s",
        ])
        b.t = 102.4  // rested 0.8 s: now it counts
        m.answerConfirm(true, source: .click)
        #expect(m.confirm == nil && b.answers.count == 1 && b.answers[0] == ("c1", true))
    }

    /// A fast move off the pill may never deliver the hover exit. The
    /// overlay's pointer poll ends the rest instead, so coming back and
    /// clicking at once is refused.
    @Test func aFastMoveOffThePillEndsTheRestWithoutAnExitEvent() {
        let (m, b) = model()
        rest(m, b, at: 101)
        b.t = 102  // rested 1 s: a click now would count
        #expect(m.confirm!.armed(at: b.t))
        m.pointerPolled(overPill: true)  // still on it: the rest goes on
        #expect(m.confirm!.armed(at: b.t))
        m.pointerPolled(overPill: false)  // left fast: no hover exit arrived
        b.t = 102.1
        m.hoverConfirm(true)  // back on the pill
        m.answerConfirm(true, source: .click)  // and a click at once
        #expect(m.confirm != nil && b.answers.isEmpty)
        #expect(b.log.last == "confirmation c1: approval by click ignored: the pointer rested on the pill less than 0.8 s")
    }

    @Test func leavingThePillRestartsTheRest() {
        let (m, b) = model()
        rest(m, b, at: 101)
        b.t = 101.5
        m.hoverConfirm(false)
        rest(m, b, at: 101.6)
        b.t = 102.2  // 1.2 s since the first arrival, 0.6 s since the second
        #expect(!m.confirm!.armed(at: b.t))
        m.answerConfirm(true, source: .click)
        #expect(b.answers.isEmpty)
        b.t = 102.4
        #expect(m.confirm!.armed(at: b.t))
        m.answerConfirm(true, source: .click)
        #expect(b.answers.count == 1 && b.answers[0].1)
    }

    /// Condition 1: a pointer move Freefall's executor posts never counts
    /// toward the rest. It neither starts one nor continues one: the rest
    /// starts again from the user's next move.
    @Test func pointerMovesFreefallPostsNeverCountTowardTheRest() {
        let (m, b) = model()
        // The executor moves the pointer onto the pill and leaves it there.
        b.injected = "Freefall was posting input"
        rest(m, b, at: 101)
        #expect(m.confirm!.restStart == nil)
        #expect(m.confirm!.hoverStart == 101)  // the countdown still pauses
        b.injected = nil
        b.t = 105  // the pointer sat there 4 s, but nobody moved it
        #expect(!m.confirm!.armed(at: b.t))
        m.answerConfirm(true, source: .click)
        #expect(b.answers.isEmpty && b.log.last?.hasSuffix("the pointer was not resting on the pill") == true)

        // The user moves onto the pill; 0.5 s in, the executor moves it again.
        rest(m, b, at: 106)
        b.injected = "the event was posted by Freefall"
        rest(m, b, at: 106.5)
        #expect(m.confirm!.restStart == nil)
        b.injected = nil
        b.t = 107  // 1 s since the user's move, but the executor's move broke it
        m.answerConfirm(true, source: .click)
        #expect(b.answers.isEmpty)
        // The rest counts again from the user's next move.
        rest(m, b, at: 107.1)
        b.t = 107.9
        m.answerConfirm(true, source: .click)
        #expect(b.answers.count == 1 && b.answers[0] == ("c1", true))
    }

    /// Condition 2: a no never waits on the rest (nor on the first second):
    /// Cancel, Esc and the time-out answer no at once, with no pointer on
    /// the pill.
    @Test func aNoNeverWaitsOnTheRest() {
        for source in [BuddyModel.ConfirmSource.click, .key, .program] {  // Cancel, Esc, a state change
            let (m, b) = model()
            m.answerConfirm(false, source: source)  // at the instant the pill appears
            #expect(m.confirm == nil && b.answers.count == 1 && b.answers[0] == ("c1", false))
        }
        // While the pointer is still moving onto the pill, or Freefall is posting.
        let (m, b) = model()
        rest(m, b, at: 100.1)
        b.injected = "Freefall was posting input"
        m.answerConfirm(false, source: .click)
        #expect(b.answers.count == 1 && b.answers[0] == ("c1", false))
        // The time-out: nobody rested on the pill and the countdown runs out.
        let (m2, b2) = model()
        m2.advance(pointer: .zero, now: m2.confirm!.start + 10.1)
        #expect(m2.confirm == nil && b2.answers.count == 1 && b2.answers[0] == ("c1", false))
    }

    /// VoiceOver's "Do it now" has no pointer: it waits only the first second.
    @Test func theAccessibilityActionNeedsNoRest() {
        let (m, b) = model()
        b.t = 101
        m.answerConfirm(true, source: .accessibility)
        #expect(b.answers.count == 1 && b.answers[0] == ("c1", true))
    }

    /// Return still on its way from the agent's typed line must not press Now:
    /// the pill has Esc for Cancel and no default action. (Read from the
    /// source: SwiftUI does not expose a view's shortcuts.)
    @Test func nowHasNoReturnShortcut() throws {
        let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("Sources/FreefallClient/UI/BuddyViews.swift")
        let source = try String(contentsOf: file, encoding: .utf8)
        let start = try #require(source.range(of: "public struct ConfirmPill: View {"))
        let end = try #require(source.range(of: "struct PillTextButton", range: start.upperBound..<source.endIndex))
        let pill = String(source[start.lowerBound..<end.lowerBound])
        #expect(!pill.contains(".defaultAction"))
        #expect(pill.contains(".keyboardShortcut(.cancelAction)"))
    }

    // MARK: Freefall's own input

    @Test func theExecutorMarksTheTimeItActs() {
        let tracker = InjectedInput()
        var t = 50.0
        tracker.clock = { t }
        #expect(!tracker.posting)
        tracker.begin()
        #expect(tracker.posting)
        tracker.begin()
        tracker.end()
        #expect(tracker.posting)  // the outer one still runs
        tracker.end()
        t += InjectedInput.grace / 2
        #expect(tracker.posting)  // events still in flight
        t += InjectedInput.grace
        #expect(!tracker.posting)
    }

    @Test func anExecutedLineCountsAsPosting() {
        let tracker = InjectedInput()
        var t = 50.0
        tracker.clock = { t }
        let e = Executor(mode: .drive, poster: RecordingPoster())
        e.injected = tracker
        _ = e.execute(.press(keys: ["return"]), mapping: nil)
        #expect(tracker.posting)
        t += 1
        #expect(!tracker.posting)
    }

    @Test func ourTagIsRecognised() throws {
        let tagged = try #require(CGEvent(keyboardEventSource: nil, virtualKey: 36, keyDown: true))
        tagged.setIntegerValueField(.eventSourceUserData, value: Freefall.eventTag)
        let plain = try #require(CGEvent(keyboardEventSource: nil, virtualKey: 36, keyDown: true))
        #expect(InjectedInput.isOurs(tagged))
        #expect(!InjectedInput.isOurs(plain))
        #expect(!InjectedInput.isOurs(nil))
    }

    @Test func theOverlayDropsKeysAndClicksFreefallPosted() throws {
        let key = try #require(CGEvent(keyboardEventSource: nil, virtualKey: 36, keyDown: true))
        let click = try #require(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown,
                                         mouseCursorPosition: CGPoint(x: 10, y: 10), mouseButton: .left))
        for (type, event) in [(NSEvent.EventType.keyDown, key), (.leftMouseDown, click)] {
            #expect(!OverlayPanel.dropsInjected(type, event), "a user's \(type) goes through")
            event.setIntegerValueField(.eventSourceUserData, value: Freefall.eventTag)
            #expect(OverlayPanel.dropsInjected(type, event), "Freefall's own \(type) is dropped")
        }
        for type in [NSEvent.EventType.keyUp, .leftMouseUp, .rightMouseDown, .otherMouseUp, .flagsChanged] {
            #expect(OverlayPanel.dropsInjected(type, key))
        }
    }

    // MARK: Layout and clickability

    @MainActor @Test func longSummaryWrapsWithinMaxWidthAndHugsShortText() async throws {
        _ = NSApplication.shared
        // SwiftUI builds its accessibility tree lazily only for an AX client;
        // turn it on for the in-process walk below, then put it back.
        // Let the AX server see this process as an application before asking
        // it for our own app element.
        NSApp.finishLaunching()
        let app = AXUIElementCreateApplication(getpid())
        let enhanced = "AXEnhancedUserInterface" as CFString
        var previous: CFTypeRef?
        let hadPrevious = AXUIElementCopyAttributeValue(app, enhanced, &previous) == .success
        _ = AXUIElementSetAttributeValue(app, enhanced, kCFBooleanTrue)
        defer {
            if hadPrevious, let previous {
                _ = AXUIElementSetAttributeValue(app, enhanced, previous)
            } else {
                _ = AXUIElementSetAttributeValue(app, enhanced, kCFBooleanFalse)
            }
        }

        let shortHost = FirstClickHostingView(rootView: ConfirmPill(
            summary: "Press Send", remaining: 10, total: 10, onApprove: { _ in }, onCancel: {}
        ))
        #expect(shortHost.acceptsFirstMouse(for: nil))
        let shortSize = shortHost.fittingSize
        #expect(shortSize.width > 120 && shortSize.width < 380)
        #expect(shortSize.height >= 34 && shortSize.height <= 40)
        await Task.yield()

        let longSummary = "type \"I found a UI issue with the approval prompt: when the follow-up text is long, it takes up the entire bar and leaves no room for the Approve button. Can you keep the button visible and clickable by letting the text wrap or truncating it instead?\""
        let longHost = FirstClickHostingView(rootView: ConfirmPill(
            summary: longSummary, remaining: 10, total: 10, onApprove: { _ in }, onCancel: {}
        ))
        let longSize = longHost.fittingSize
        #expect(longSize.width <= ConfirmPill.defaultMaxWidth + 1)
        #expect(longSize.width > shortSize.width)
        #expect(longSize.height > shortSize.height && longSize.height <= 72)

        // Render off-screen so we can verify Cancel and Now stay inside the pill frame.
        let win = NSWindow(
            contentRect: CGRect(x: -10_000, y: -10_000, width: longSize.width, height: longSize.height),
            styleMask: .borderless, backing: .buffered, defer: false
        )
        win.contentView = longHost
        longHost.frame = CGRect(origin: .zero, size: longSize)
        win.orderFrontRegardless()
        defer { win.orderOut(nil) }
        win.displayIfNeeded()
        longHost.layoutSubtreeIfNeeded()
        func collectButtons(_ el: AnyObject, into out: inout [(String, CGRect)]) {
            let label = (el.accessibilityLabel?() ?? nil) ?? (el.accessibilityTitle?() ?? nil)
            if let role = el.accessibilityRole?(), role == .button,
               let label,
               let frame = el.accessibilityFrame?() {
                out.append((label, frame))
            }
            if let kids = el.accessibilityChildren?() as? [AnyObject] {
                for k in kids { collectButtons(k, into: &out) }
            }
        }
        var buttons: [(String, CGRect)] = []
        let deadline = ContinuousClock.now + .seconds(2)
        while ContinuousClock.now < deadline {
            buttons.removeAll()
            collectButtons(longHost, into: &buttons)
            if buttons.contains(where: { $0.0 == "Cancel" }) && buttons.contains(where: { $0.0 == "Now" }) { break }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        let cancel = try #require(buttons.first(where: { $0.0 == "Cancel" })?.1,
                                  "Cancel button is missing from the pill's accessibility tree")
        let now = try #require(buttons.first(where: { $0.0 == "Now" })?.1,
                               "Now button is missing from the pill's accessibility tree")
        let pillFrame = win.frame
        #expect(cancel.width >= 30 && cancel.height >= 18)
        #expect(now.width >= 24 && now.height >= 18)
        #expect(cancel.minX >= pillFrame.minX && cancel.maxX <= pillFrame.maxX + 1)
        #expect(now.minX >= pillFrame.minX && now.maxX <= pillFrame.maxX + 1)
        #expect(cancel.maxX <= now.minX + 1)
        await Task.yield()

        let unbroken = String(repeating: "x", count: 400)
        let unbrokenHost = FirstClickHostingView(rootView: ConfirmPill(
            summary: unbroken, remaining: 10, total: 10, onApprove: { _ in }, onCancel: {}
        ))
        let unbrokenSize = unbrokenHost.fittingSize
        #expect(unbrokenSize.width <= ConfirmPill.defaultMaxWidth + 1)
        #expect(unbrokenSize.height <= 72)
        await Task.yield()

        // LabelPill also stays capped on long text so the Stop button remains visible.
        let labelHost = FirstClickHostingView(rootView: LabelPill(
            state: .working, text: String(repeating: "working ", count: 40), onStop: {}
        ))
        #expect(labelHost.fittingSize.width <= LabelPill.defaultMaxWidth + 1)
    }

    @MainActor @Test func maxPillWidthFitsNarrowAndDegenerateScreens() {
        #expect(OverlayRootView.maxPillWidth(for: 1512) == ConfirmPill.defaultMaxWidth)
        #expect(OverlayRootView.maxPillWidth(for: 240) == 224)
        #expect(OverlayRootView.maxPillWidth(for: 240) <= 240 - PillPlacement.margin * 2)
        for width: CGFloat in [0, 8, 16] {
            #expect(OverlayRootView.maxPillWidth(for: width) == 0)
            #expect(OverlayRootView.maxPillWidth(for: width) <= max(0, width - PillPlacement.margin * 2))
        }
        for width in stride(from: CGFloat(0), through: 1600, by: 37) {
            let maxWidth = OverlayRootView.maxPillWidth(for: width)
            #expect(maxWidth <= max(0, width - PillPlacement.margin * 2))
            #expect(maxWidth <= ConfirmPill.defaultMaxWidth)
        }
    }

    @MainActor @Test func narrowPositiveCapDoesNotShrinkFixedButtonsOutOfReportedSize() async throws {
        _ = NSApplication.shared
        let cap: CGFloat = 60
        let host = FirstClickHostingView(rootView: ConfirmPill(
            summary: "Press Send", remaining: 10, total: 10, maxWidth: cap, onApprove: { _ in }, onCancel: {}
        ))
        let size = host.fittingSize
        #expect(size.width > cap)
        #expect(size.width > 120)  // fixed ring, countdown, Cancel and Now need this much
        #expect(size.height >= 34 && size.height <= 72)
        await Task.yield()
    }

    @MainActor @Test func zeroCapacityScreenSkipsPillRendering() async throws {
        _ = NSApplication.shared
        let m = BuddyModel()
        m.clock = { 100 }
        m.requestConfirm(id: "c1", summary: "Press Send", countdown: 10)
        let tip = m.pose.tip
        let size = CGSize(width: 16, height: 900)
        let origin = CGPoint(x: tip.x - 8, y: tip.y - 450)
        let bounds = CGRect(origin: origin, size: size)
        let screens = [PillPlacement.Screen(bounds: bounds, visible: bounds)]
        #expect(OverlayRootView.maxPillWidth(for: size.width) == 0)

        var owners: [(CGDirectDisplayID, Bool)] = []
        let host = FirstClickHostingView(rootView: OverlayRootView(
            model: m, origin: origin, size: size, screens: screens, index: 0,
            displayID: 7, onPillOwner: { owners.append(($0, $1)) }
        ))
        let win = NSWindow(
            contentRect: CGRect(x: -10_000, y: -10_000, width: size.width, height: size.height),
            styleMask: .borderless, backing: .buffered, defer: false
        )
        win.contentView = host
        host.frame = CGRect(origin: .zero, size: size)
        win.orderFrontRegardless()
        defer { win.orderOut(nil) }
        win.displayIfNeeded()
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(nanoseconds: 100_000_000)
        #expect(m.pillRect == nil)
        #expect(!owners.contains { $0.1 })
    }

    @MainActor @Test func companionOffConfirmationCapsuleFitsNarrowDisplay() async throws {
        _ = NSApplication.shared
        NSApp.finishLaunching()
        let app = AXUIElementCreateApplication(getpid())
        let enhanced = "AXEnhancedUserInterface" as CFString
        var previous: CFTypeRef?
        let hadPrevious = AXUIElementCopyAttributeValue(app, enhanced, &previous) == .success
        _ = AXUIElementSetAttributeValue(app, enhanced, kCFBooleanTrue)
        defer {
            if hadPrevious, let previous {
                _ = AXUIElementSetAttributeValue(app, enhanced, previous)
            } else {
                _ = AXUIElementSetAttributeValue(app, enhanced, kCFBooleanFalse)
            }
        }

        let m = BuddyModel()
        m.clock = { 0 }
        m.visible = false
        m.requestConfirm(
            id: "c1",
            summary: "type \"a long confirmation summary that would push the Now button off the right edge of a narrow display if it did not wrap within the available width\"",
            countdown: 10
        )
        let size = CGSize(width: 400, height: 900)
        let origin = CGPoint.zero
        let bounds = CGRect(origin: origin, size: size)
        let screens = [PillPlacement.Screen(bounds: bounds, visible: bounds)]
        m.capsuleOrigin = CGPoint(x: PillPlacement.margin, y: 100)
        #expect(m.indicatorKind == .capsule)
        #expect(OverlayRootView.maxPillWidth(for: size.width) == 384)

        var owners: [(CGDirectDisplayID, Bool)] = []
        let host = FirstClickHostingView(rootView: OverlayRootView(
            model: m, origin: origin, size: size, screens: screens, index: 0,
            displayID: 7, onPillOwner: { owners.append(($0, $1)) }
        ))
        let win = NSWindow(
            contentRect: CGRect(x: -10_000, y: -10_000, width: size.width, height: size.height),
            styleMask: .borderless, backing: .buffered, defer: false
        )
        win.contentView = host
        host.frame = CGRect(origin: .zero, size: size)
        win.orderFrontRegardless()
        defer { win.orderOut(nil) }
        win.displayIfNeeded()
        host.layoutSubtreeIfNeeded()

        func collectButtons(_ el: AnyObject, into out: inout [(String, CGRect)]) {
            let label = (el.accessibilityLabel?() ?? nil) ?? (el.accessibilityTitle?() ?? nil)
            if let role = el.accessibilityRole?(), role == .button,
               let label,
               let frame = el.accessibilityFrame?() {
                out.append((label, frame))
            }
            if let kids = el.accessibilityChildren?() as? [AnyObject] {
                for k in kids { collectButtons(k, into: &out) }
            }
        }
        var buttons: [(String, CGRect)] = []
        let deadline = ContinuousClock.now + .seconds(2)
        while ContinuousClock.now < deadline {
            buttons.removeAll()
            collectButtons(host, into: &buttons)
            if buttons.contains(where: { $0.0 == "Cancel" }) && buttons.contains(where: { $0.0 == "Now" }) { break }
            try await Task.sleep(nanoseconds: 25_000_000)
        }
        let capsule = try #require(m.capsuleRect, "capsule frame was not published")
        #expect(capsule.width <= OverlayRootView.maxPillWidth(for: size.width))
        #expect(capsule.minX >= bounds.minX && capsule.maxX <= bounds.maxX)
        let cancels = buttons.filter { $0.0 == "Cancel" }
        let nows = buttons.filter { $0.0 == "Now" }
        let cancel = try #require(cancels.first?.1, "Cancel button is missing from the capsule's accessibility tree")
        let now = try #require(nows.first?.1, "Now button is missing from the capsule's accessibility tree")
        let frame = win.frame
        for r in cancels.map(\.1) + nows.map(\.1) {
            #expect(r.minX >= frame.minX - 1 && r.maxX <= frame.maxX + 1)
        }
        #expect(cancel.width >= 30 && cancel.height >= 18)
        #expect(now.width >= 24 && now.height >= 18)
        #expect(cancels.contains { c in nows.contains { n in c.1.maxX <= n.1.minX + 1 } })
    }

    @MainActor @Test func movingToZeroCapacityDisplayClearsPillRectAndOwner() async throws {
        _ = NSApplication.shared
        let m = BuddyModel()
        let now = BuddyModel.now
        m.clock = { now }
        m.followPointer = false
        m.advance(pointer: .zero, now: now)
        m.requestConfirm(id: "c1", summary: "Press Send", countdown: 10)

        let tip = m.pose.tip
        let normalOrigin = CGPoint(x: tip.x - 450, y: tip.y - 400)
        let normalSize = CGSize(width: 900, height: 800)
        let boundsA = CGRect(origin: normalOrigin, size: normalSize)
        let narrowOrigin = CGPoint(x: boundsA.maxX, y: normalOrigin.y)
        let narrowSize = CGSize(width: 16, height: 800)
        let boundsB = CGRect(origin: narrowOrigin, size: narrowSize)
        let screens = [
            PillPlacement.Screen(bounds: boundsA, visible: boundsA),
            PillPlacement.Screen(bounds: boundsB, visible: boundsB),
        ]
        #expect(OverlayRootView.maxPillWidth(for: normalSize.width) > 0)
        #expect(OverlayRootView.maxPillWidth(for: narrowSize.width) == 0)

        let overlay = OverlayController()
        var owners: [(CGDirectDisplayID, Bool)] = []
        let onOwner: (CGDirectDisplayID, Bool) -> Void = { id, owns in
            owners.append((id, owns))
            overlay.pillOwnerChanged(id, owns: owns)
        }
        let hostA = FirstClickHostingView(rootView: OverlayRootView(
            model: m, origin: normalOrigin, size: normalSize, screens: screens, index: 0,
            displayID: 10, onPillOwner: onOwner
        ))
        let winA = NSWindow(
            contentRect: CGRect(x: -20_000, y: -20_000, width: normalSize.width, height: normalSize.height),
            styleMask: .borderless, backing: .buffered, defer: false
        )
        winA.contentView = hostA
        hostA.frame = CGRect(origin: .zero, size: normalSize)
        winA.orderFrontRegardless()
        defer { winA.orderOut(nil) }
        winA.displayIfNeeded()
        hostA.layoutSubtreeIfNeeded()

        var deadline = ContinuousClock.now + .seconds(2)
        while (m.pillRect == nil || overlay.pillOwnerID != 10) && ContinuousClock.now < deadline {
            winA.displayIfNeeded()
            hostA.layoutSubtreeIfNeeded()
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        #expect(m.pillRect != nil)
        #expect(overlay.pillOwnerID == 10)

        let hostB = FirstClickHostingView(rootView: OverlayRootView(
            model: m, origin: narrowOrigin, size: narrowSize, screens: screens, index: 1,
            displayID: 11, onPillOwner: onOwner
        ))
        let winB = NSWindow(
            contentRect: CGRect(x: -30_000, y: -20_000, width: narrowSize.width, height: narrowSize.height),
            styleMask: .borderless, backing: .buffered, defer: false
        )
        winB.contentView = hostB
        hostB.frame = CGRect(origin: .zero, size: narrowSize)
        winB.orderFrontRegardless()
        defer { winB.orderOut(nil) }
        winB.displayIfNeeded()
        hostB.layoutSubtreeIfNeeded()

        // Move the tip from the normal display to the zero-capacity one.
        m.fly(to: CGPoint(x: boundsB.midX, y: boundsB.midY))
        m.advance(pointer: .zero, now: now + 3)
        deadline = ContinuousClock.now + .seconds(2)
        while (m.pillRect != nil || overlay.pillOwnerID != nil) && ContinuousClock.now < deadline {
            winA.displayIfNeeded()
            winB.displayIfNeeded()
            hostA.layoutSubtreeIfNeeded()
            hostB.layoutSubtreeIfNeeded()
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        #expect(m.pillRect == nil)
        #expect(overlay.pillOwnerID == nil)
        #expect(owners.contains { $0 == (11, false) })
    }

    @Test func pillHitRectClipsToOwnerDisplayAtSeam() throws {
        let displayA: CGDirectDisplayID = 1
        let displayB: CGDirectDisplayID = 2
        let boundsA = CGRect(x: 0, y: 0, width: 1440, height: 900)
        // The pill slightly overflows display A's right seam into display B,
        // and its 2 pt hit padding crosses further.
        let pill = CGRect(x: 1200, y: 800, width: 242, height: 34)
        let hit = try #require(PillHitTest.hitRect(pill: pill, ownerDisplayBounds: boundsA))
        #expect(hit.minX == pill.minX - PillHitTest.padding)
        #expect(hit.maxX == boundsA.maxX)
        #expect(hit.minY == pill.minY - PillHitTest.padding)
        #expect(hit.maxY == pill.maxY + PillHitTest.padding)

        let insideA = CGPoint(x: 1439, y: 815)
        let atSeam = CGPoint(x: boundsA.maxX, y: 815)
        let onBSide = CGPoint(x: boundsA.maxX + 1, y: 815)
        #expect(PillHitTest.panelTakesMouse(panelDisplayID: displayA, ownerDisplayID: displayA,
                                           hitRect: hit, pointer: insideA))
        #expect(!PillHitTest.panelTakesMouse(panelDisplayID: displayA, ownerDisplayID: displayA,
                                             hitRect: hit, pointer: onBSide))
        // Display B must reject even a point that lies inside the hit rect:
        // the owning display is the only panel that may take the mouse.
        #expect(!PillHitTest.panelTakesMouse(panelDisplayID: displayB, ownerDisplayID: displayA,
                                             hitRect: hit, pointer: insideA))
        for point in [atSeam, onBSide] {
            #expect(!PillHitTest.panelTakesMouse(panelDisplayID: displayB, ownerDisplayID: displayA,
                                                 hitRect: hit, pointer: point))
            #expect(!PillHitTest.panelTakesMouse(panelDisplayID: displayB, ownerDisplayID: displayB,
                                                 hitRect: hit, pointer: point))
        }
        #expect(PillHitTest.hitRect(pill: pill, ownerDisplayBounds: nil) == nil)
        #expect(PillHitTest.hitRect(pill: nil, ownerDisplayBounds: boundsA) == nil)
        #expect(!PillHitTest.panelTakesMouse(panelDisplayID: displayA, ownerDisplayID: nil,
                                             hitRect: hit, pointer: insideA))
        let pillOnB = CGRect(x: 1500, y: 800, width: 200, height: 34)
        #expect(PillHitTest.hitRect(pill: pillOnB, ownerDisplayBounds: boundsA) == nil)
    }

    @MainActor @Test func pillOwnerTracksPublishingAndClearingDisplay() {
        let overlay = OverlayController()
        #expect(overlay.pillOwnerID == nil)
        overlay.pillOwnerChanged(1, owns: true)
        #expect(overlay.pillOwnerID == 1)
        overlay.pillOwnerChanged(2, owns: false)
        #expect(overlay.pillOwnerID == 1)
        overlay.pillOwnerChanged(1, owns: false)
        #expect(overlay.pillOwnerID == nil)
    }

    @MainActor @Test func wrappedTwoLinePillFitsVisibleFrameAndSlotHeight() {
        _ = NSApplication.shared
        let screen = PillPlacement.Screen(
            bounds: CGRect(x: 0, y: 0, width: 1440, height: 900),
            visible: CGRect(x: 0, y: 25, width: 1440, height: 805)
        )
        // A long summary wraps to two lines at the 520 pt cap.
        let maxWidth = OverlayRootView.maxPillWidth(for: screen.visible.width)
        #expect(maxWidth == ConfirmPill.defaultMaxWidth)
        let longSummary = "type \"I found a UI issue with the approval prompt: when the follow-up text is long, it takes up the entire bar and leaves no room for the Approve button. Can you keep the button visible and clickable by letting the text wrap or truncating it instead?\""
        let host = FirstClickHostingView(rootView: ConfirmPill(
            summary: longSummary, remaining: 10, total: 10, maxWidth: maxWidth,
            onApprove: { _ in }, onCancel: {}
        ))
        let twoLine = host.fittingSize
        #expect(twoLine.width <= maxWidth + 1)
        #expect(twoLine.height > 40 && twoLine.height <= 72)
        #expect(twoLine.height <= OverlayRootView.pillSlotHeight)
        let allowed = screen.visible.insetBy(dx: PillPlacement.margin - 0.001, dy: PillPlacement.margin - 0.001)
        for target in [CGPoint(x: 700, y: 400), CGPoint(x: 1430, y: 400), CGPoint(x: 60, y: 840)] {
            let body = CGPoint(x: target.x + Theme.Buddy.tipToCenter.width, y: target.y + Theme.Buddy.tipToCenter.height)
            let c = PillPlacement.center(body: body, size: twoLine, visible: screen.visible)
            let frame = CGRect(x: c.x - twoLine.width / 2, y: c.y - twoLine.height / 2,
                               width: twoLine.width, height: twoLine.height)
            #expect(allowed.contains(frame))
        }
    }
}
