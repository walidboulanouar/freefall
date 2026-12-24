import Foundation
import Testing
@testable import FreefallCore

/// The frame fence: a command planned on a screen that is gone is refused
/// right before it posts input. Pure bookkeeping, no screen, no clock.
@Suite struct FrameFenceTests {
    static let cols = 256, rows = 160
    /// A 1280 x 800 frame of a 1280 x 800 pt display: one cell is 5 x 5 px.
    let map = Mapping(shotW: 1280, shotH: 800, display: DisplayGeometry(id: 1, x: 0, y: 0, widthPt: 1280, heightPt: 800, scale: 1))
    let still = [UInt8](repeating: 200, count: cols * rows)

    func fence(_ mode: FenceMode = .on) -> FrameFence {
        let f = FrameFence(cols: Self.cols, rows: Self.rows)
        f.mode = mode
        f.focusSeen(FocusedWindow(pid: 10, window: 1), at: 0)
        f.frameChanged(from: nil, to: still, threshold: 6, at: 0, mapping: map)
        return f
    }

    /// `still` with another colour in a rectangle of frame pixels.
    func changed(_ x: Int, _ y: Int, _ w: Int, _ h: Int) -> [UInt8] {
        var g = still
        for r in (y / 5)..<((y + h) / 5) { for c in (x / 5)..<((x + w) / 5) { g[r * Self.cols + c] = 20 } }
        return g
    }

    func show(_ f: FrameFence, _ grid: [UInt8], at t: Double) {
        f.frameChanged(from: still, to: grid, threshold: 6, at: t, mapping: map)
    }

    func why(_ f: FrameFence, _ line: String, _ s: FenceStamp?) -> FrameFence.Reason? {
        let kind = CommandParser.parse(line)!.command!.fenceClass(pointer: (640, 400), dragging: false)
        return f.check(kind, frame: s?.frame, focus: s?.focus, mapping: map).reason
    }

    static let pointer = ["click 640 400", "double 640 400", "click 640 400 right", "drag 100 100 640 400", "drag 640 400 100 100", "hold mouse"]
    static let keys = [#"type "hello""#, "press cmd+s", "hold shift", "scroll 640 400 0 -300", "move 640 400"]
    static let elements = ["press #3", #"type #3 "x""#, "focus #3"]
    static let free = ["release mouse", "release all", "wait 10", #"say "hi""#, "done", "inspect 0 0 10 10", #"note "n""#, #"open "Safari""#,
                       "point 640 400", "circle 640 400 20", "clear"]

    @Test(arguments: [FenceMode.on, .strict]) func nothingChangedPasses(mode: FenceMode) {
        let f = fence(mode)
        let s = f.stamp(capturedAt: 0.1)
        for line in Self.pointer + Self.keys + Self.elements + Self.free { #expect(why(f, line, s) == nil, "\(line)") }
    }

    @Test func aNewFrameRefusesAClickOnWhatChangedOnly() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        show(f, changed(600, 380, 80, 40), at: 0.5)
        #expect(f.frameGenID == s.frame + 1 && f.focusGenID == s.focus)
        for line in Self.pointer { #expect(why(f, line, s) == .targetChanged, "\(line)") }
        #expect(why(f, "click 200 200", s) == nil)  // far from the change
        // Typing, keys, scrolling and element lines survive a changed picture.
        for line in Self.keys + Self.elements + Self.free { #expect(why(f, line, s) == nil, "\(line)") }
        // Planned on the new frame: fine again.
        #expect(why(f, "click 640 400", f.stamp(capturedAt: 0.5)) == nil)
    }

    @Test func theEdgeOfTheTargetIs48Pixels() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        show(f, changed(700, 380, 50, 40), at: 0.5)
        #expect(why(f, "click 640 400", s) == nil)  // 60 px away
        #expect(why(f, "click 655 400", s) == .targetChanged)  // 45 px away
    }

    @Test func twoSmallChangesDoNotRefuseWhatLiesBetweenThem() {
        // One rectangle around both would cover the whole screen.
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        var g = changed(0, 0, 60, 20)
        for r in 155..<160 { for c in 240..<256 { g[r * Self.cols + c] = 20 } }
        show(f, g, at: 0.5)
        #expect(why(f, "click 640 400", s) == nil)
    }

    @Test func aFocusChangeRefusesEveryKindOfInput() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.focusSeen(FocusedWindow(pid: 10, window: 2), at: 0.5)  // a dialog of the same app
        #expect(f.frameGenID == s.frame + 1 && f.focusGenID == s.focus + 1)
        for line in Self.pointer + Self.keys + Self.elements { #expect(why(f, line, s) == .windowChanged, "\(line)") }
        for line in Self.free { #expect(why(f, line, s) == nil, "\(line)") }
    }

    @Test func theUsersOwnInputCountsAsBoth() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.userInput(at: 0.5)
        #expect(f.frameGenID == s.frame + 1 && f.focusGenID == s.focus + 1)
        #expect(why(f, "click 200 200", s) == .userInput && why(f, "press a", s) == .userInput)
    }

    @Test func strictRefusesAnyNewerFrameForClicksButNotForKeys() {
        let f = fence(.strict)
        let s = f.stamp(capturedAt: 0.1)
        show(f, changed(0, 0, 60, 20), at: 0.5)
        for line in Self.pointer + Self.elements { #expect(why(f, line, s) == .frameChanged, "\(line)") }
        for line in Self.keys + Self.free { #expect(why(f, line, s) == nil, "\(line)") }
    }

    @Test func aLineWithoutGenerationsIsRefusedAndOffChecksNothing() {
        let f = fence()
        for line in Self.pointer + Self.keys + Self.elements { #expect(why(f, line, nil) == .noGeneration, "\(line)") }
        #expect(why(f, "release all", nil) == nil)
        #expect(f.check(.focus, frame: 1, focus: nil, mapping: map).reason == .noGeneration)
        f.focusSeen(FocusedWindow(pid: 11, window: 5), at: 1)
        f.mode = .off
        #expect(why(f, "click 640 400", nil) == nil)
    }

    @Test func aFrameCapturedBeforeAChangeWasNoticedCarriesTheOldGenerations() {
        let f = fence()
        let old = f.stamp(capturedAt: 0.1)
        f.focusSeen(FocusedWindow(pid: 10, window: 2), at: 1.0)
        #expect(f.stamp(capturedAt: 0.9) == old)  // processed late: may not show the dialog
        #expect(f.stamp(capturedAt: 1.0) == FenceStamp(frame: old.frame + 1, focus: old.focus + 1))
    }

    @Test func theFirstWindowAndAnUnreadableOneAreNoChange() {
        let f = FrameFence(cols: Self.cols, rows: Self.rows)
        f.focusSeen(nil, at: 0)
        f.focusSeen(FocusedWindow(pid: 10, window: 1), at: 1)
        f.focusSeen(nil, at: 2)
        f.focusSeen(FocusedWindow(pid: 10, window: 1), at: 3)
        #expect(f.focusGenID == 0 && f.frameGenID == 0)
    }

    // MARK: Freefall's own actions

    @Test func whatOurClickChangesUnderItDoesNotRefuseTheNextLine() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.actionBegan(at: 0.5, points: [(640, 400)], pids: [10])
        f.actionEnded(at: 0.6, inputPID: 10)
        show(f, changed(620, 390, 40, 20), at: 0.8)  // the checkbox we ticked
        #expect(f.frameGenID == s.frame + 1)  // the picture did change
        #expect(why(f, "click 640 400", s) == nil && why(f, "click 680 400", s) == nil)
        // The same change with no action of ours behind it, a second later on.
        show(f, changed(620, 390, 40, 20), at: 1.7)
        #expect(why(f, "click 640 400", s) == .targetChanged)
    }

    @Test func whatOurClickChangesElsewhereStillRefuses() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.actionBegan(at: 0.5, points: [(100, 100)], pids: [10])
        f.actionEnded(at: 0.6, inputPID: 10)
        show(f, changed(300, 200, 700, 400), at: 0.8)  // a sheet opened over the next target
        #expect(why(f, "click 640 400", s) == .targetChanged)
    }

    @Test func textWeTypeFillsTheLineOfItsFieldOnly() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.actionBegan(at: 0.5, points: [(200, 400)], pids: [10])
        f.actionEnded(at: 0.55, inputPID: 10)
        f.actionBegan(at: 0.6, points: [], pids: [10], typing: true)
        f.actionEnded(at: 0.7, inputPID: 10)
        show(f, changed(150, 390, 500, 20), at: 0.9)
        #expect(why(f, "click 640 430", s) == nil)  // the next field, 30 px below
        show(f, changed(150, 440, 500, 100), at: 1.0)  // a suggestion list opened under it
        #expect(why(f, "click 640 430", s) == .targetChanged)
    }

    @Test func focusOurActionMovesIsExpectedInItsOwnAppsOnly() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.actionBegan(at: 0.5, points: [(640, 400)], pids: [20])
        f.actionEnded(at: 0.6, inputPID: nil)
        f.focusSeen(FocusedWindow(pid: 20, window: 7), at: 0.7)  // the app we clicked came forward
        f.focusSeen(FocusedWindow(pid: 20, window: 8), at: 1.5)  // and opened a window
        #expect(f.focusGenID == s.focus)
        f.focusSeen(FocusedWindow(pid: 30, window: 9), at: 1.55)  // another app takes the focus
        #expect(f.focusGenID == s.focus + 1)
    }

    @Test func aShortcutMayBringAnyAppForwardAndOpenGetsLonger() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.actionBegan(at: 0.5, points: [], pids: [], anyFocus: true)
        f.actionEnded(at: 0.6, inputPID: nil)
        f.focusSeen(FocusedWindow(pid: 20, window: 7), at: 1.5)
        #expect(f.focusGenID == s.focus)
        f.actionBegan(at: 2, points: [], pids: [], anyFocus: true, echo: FrameFence.openEcho)
        f.actionEnded(at: 2.1, inputPID: 30)
        f.focusSeen(FocusedWindow(pid: 30, window: 1), at: 5)
        #expect(f.focusGenID == s.focus && f.inputPID == 30)
        f.focusSeen(FocusedWindow(pid: 40, window: 1), at: 5.2)
        #expect(f.focusGenID == s.focus + 1)
    }

    @Test func aBlinkingCaretNextToTheTargetIsNoChange() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        show(f, changed(630, 390, 5, 20), at: 0.5)  // one column of cells
        #expect(why(f, "click 640 400", s) == nil)
        show(f, changed(630, 390, 10, 20), at: 0.9)
        #expect(why(f, "click 640 400", s) == .targetChanged)
    }

    @Test func aFrameOfAnotherSizeChangedEverywhere() {
        let f = fence()
        let s = f.stamp(capturedAt: 0.1)
        f.frameChanged(from: nil, to: still, threshold: 6, at: 0.5, mapping: map)
        #expect(why(f, "click 20 20", s) == .targetChanged)
        #expect(f.check(.pointer([(20, 20)]), frame: s.frame, focus: s.focus, mapping: nil).reason == .targetChanged)
    }

    // MARK: Lines and logs

    @Test func classesFollowTheHeldButton() {
        #expect(Command.move(x: 1, y: 2).fenceClass(pointer: nil, dragging: false) == .focus)
        #expect(Command.move(x: 1, y: 2).fenceClass(pointer: nil, dragging: true) == .free)
        #expect(Command.holdMouse(button: .left).fenceClass(pointer: (3, 4), dragging: false) == .pointer([(3, 4)]))
        #expect(Command.holdMouse(button: .left).fenceClass(pointer: nil, dragging: false) == .focus)
        #expect(Command.drag(x1: 1, y1: 2, x2: 3, y2: 4).fenceClass(pointer: nil, dragging: false) == .pointer([(1, 2), (3, 4)]))
    }

    @Test func logLinesHoldNumbersAndTheVerbOnly() {
        let pass = FrameFence.Verdict(reason: nil, now: FenceStamp(frame: 1042, focus: 3))
        #expect(FrameFence.logLine("click", frame: 1042, focus: 3, pass)
            == "[FENCE PASS] action=click cmd_gen=1042 cur_gen=1042 cmd_focus=3 cur_focus=3")
        let no = FrameFence.Verdict(reason: .windowChanged, now: FenceStamp(frame: 1045, focus: 4))
        #expect(FrameFence.logLine("click", frame: 1042, focus: 3, no)
            == "[FENCE REJECT] action=click cmd_gen=1042 cur_gen=1045 cmd_focus=3 cur_focus=4 reason=window_changed")
        #expect(FrameFence.logLine("type", frame: nil, focus: nil, no).contains("cmd_gen=none"))
    }

    @Test func theBrainNamesTheMode() throws {
        func mode(_ extra: String) throws -> FenceMode {
            try JSONDecoder().decode(SessionCreated.self, from: Data(#"{"session":"s","brain":"b"\#(extra)}"#.utf8)).fenceMode
        }
        #expect(try mode("") == .off)  // an older brain returns no generations
        #expect(try mode(#","fence":"on""#) == .on && mode(#","fence":"strict""#) == .strict && mode(#","fence":"off""#) == .off)
        #expect(try mode(#","fence":"paranoid""#) == .on)
    }

    @Test func generationsTravelBothWaysAndAreLeftOutWithoutAFence() throws {
        let stamp = FenceStamp(frame: 1042, focus: 3)
        let meta = FrameMeta(seq: 1, width: 2, height: 3, display: 1, scale: 1, changedRect: [], fence: stamp)
        let sent = try #require(String(data: JSONEncoder().encode(JSONValue.from(meta)), encoding: .utf8))
        #expect(sent.contains(#""frame_gen_id":1042"#) && sent.contains(#""focus_gen_id":3"#))
        let bare = FrameMeta(seq: 1, width: 2, height: 3, display: 1, scale: 1, changedRect: [])
        #expect(try !String(decoding: JSONEncoder().encode(bare), as: UTF8.self).contains("gen_id"))
        let cmd = try JSONDecoder().decode(WireCommand.self, from: Data(#"{"cmd_id":"c","line":"click 1 2","frame_gen_id":1042,"focus_gen_id":3}"#.utf8))
        #expect(cmd.frame_gen_id == 1042 && cmd.focus_gen_id == 3)
        #expect(try JSONDecoder().decode(WireCommand.self, from: Data(#"{"cmd_id":"c","line":"click 1 2"}"#.utf8)).frame_gen_id == nil)
    }
}
