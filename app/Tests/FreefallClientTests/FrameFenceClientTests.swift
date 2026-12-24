import CoreGraphics
import CoreVideo
import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

/// The frame fence in the client: frames carry their generations, and every
/// command is compared with the screen on the executor's queue right before
/// it runs. Offline: dry-run or a recording poster, pixel buffers made here,
/// a fake focused window; nothing is captured or posted.
@MainActor @Suite struct FrameFenceClientTests {
    final class Box<T>: @unchecked Sendable { var value: T; init(_ v: T) { value = v } }

    /// 1280 x 800 px, one cell of the grid is 5 x 5 px.
    let area = DisplayGeometry(id: 1, x: 0, y: 0, widthPt: 1280, heightPt: 800, scale: 1)

    struct Rig {
        var session: ClientSession
        var capturer: ScreenCapturer
        var window: Box<FocusedWindow?>
        var frames: Box<[CapturedFrame]>
        var done: Box<[(WireCommand, ExecOutcome)]>
        var log: Box<[String]>
        var sent: Box<[Envelope]>
        /// What Drive and Background would have posted.
        var poster: RecordingPoster
    }

    func rig(_ mode: InputMode = .dryRun, fence: String? = "on") -> Rig {
        var cfg = SessionConfig()
        cfg.mode = mode
        cfg.driveConsent = true
        cfg.captureEnabled = false
        cfg.inputTap = false
        cfg.flyToTargets = false
        let poster = RecordingPoster()
        let s = ClientSession(config: cfg, poster: poster)
        s.executor.pointerLocation = { (0, 0) }
        let window = Box<FocusedWindow?>(FocusedWindow(pid: 10, window: 1))
        s.focusProbe = { window.value }
        var created = SessionCreated(session: "s_1", brain: "b")
        created.fence = fence
        #expect(s.created(created))
        s.stateTimer?.invalidate()
        let frames = Box<[CapturedFrame]>([]), done = Box<[(WireCommand, ExecOutcome)]>([])
        let log = Box<[String]>([]), sent = Box<[Envelope]>([])
        s.events.commandDone = { done.value.append(($0, $1)) }
        s.events.log = { log.value.append($0) }
        s.connection.sentTap = { sent.value.append($0) }
        let wired = s.newCapturer()
        let c = ScreenCapturer(options: CaptureOptions(), clock: s.clock) { frames.value.append($0) }
        c.fence = wired.fence
        c.focusProbe = wired.focusProbe
        c.display = area
        c.fullDisplay = area
        c.secureFields = { _ in .mask([]) }
        c.passwordManagerWindows = { [] }
        c.snapshot = { _, answer in answer(nil) }
        s.capturer = c
        return Rig(session: s, capturer: c, window: window, frames: frames, done: done, log: log, sent: sent, poster: poster)
    }

    /// A white frame with black rectangles (x, y, w, h).
    func picture(_ dark: [CGRect] = []) throws -> CVPixelBuffer {
        var buffer: CVPixelBuffer?
        CVPixelBufferCreate(nil, 1280, 800, kCVPixelFormatType_32BGRA, nil, &buffer)
        let pb = try #require(buffer)
        CVPixelBufferLockBaseAddress(pb, [])
        let base = try #require(CVPixelBufferGetBaseAddress(pb)), row = CVPixelBufferGetBytesPerRow(pb)
        memset(base, 255, row * 800)
        for r in dark { for y in Int(r.minY)..<Int(r.maxY) { memset(base + y * row + Int(r.minX) * 4, 0, Int(r.width) * 4) } }
        CVPixelBufferUnlockBaseAddress(pb, [])
        return pb
    }

    /// The capturer sees `pb` now; the frame it sent also reaches the session.
    @discardableResult
    func see(_ r: Rig, _ pb: CVPixelBuffer) throws -> CapturedFrame {
        let before = r.frames.value.count
        r.capturer.lastSent = -1  // send it also when nothing changed
        r.capturer.queue.sync { r.capturer.process(pb, status: nil, displayTime: nil, captured: r.session.clock.now()) }
        #expect(r.frames.value.count == before + 1)
        let f = try #require(r.frames.value.last)
        r.session.frames[f.seq] = f.mapping
        r.session.latest = f.mapping
        r.session.history.record(seq: f.seq, ts: f.ts, changedRect: f.changedRect)
        return f
    }

    @discardableResult
    func run(_ r: Rig, _ line: String, on f: CapturedFrame, stamped: Bool = true) async throws -> ExecOutcome {
        let n = r.done.value.count
        r.session.queue.append(WireCommand(cmdID: "c\(n)", line: line, frameSeq: f.seq, mode: r.session.config.mode.rawValue,
                                           fence: stamped ? f.fence : nil))
        r.session.pump()
        let end = Date().addingTimeInterval(5)
        while r.done.value.count == n && Date() < end { try await Task.sleep(nanoseconds: 2_000_000) }
        #expect(r.done.value.count == n + 1)
        return try #require(r.done.value.last).1
    }

    // MARK: Frames

    @Test func framesCarryGenerationsThatGrowWithTheScreen() throws {
        let r = rig()
        let a = try see(r, picture())
        let same = try see(r, picture())
        let moved = try see(r, picture([CGRect(x: 100, y: 100, width: 50, height: 50)]))
        #expect(a.fence == FenceStamp(frame: 1, focus: 0) && same.fence == a.fence)
        #expect(moved.fence == FenceStamp(frame: 2, focus: 0))
        #expect(moved.meta.frame_gen_id == 2 && moved.meta.focus_gen_id == 0)
        // The dialog is noticed with this frame, whose pixels may predate it...
        r.window.value = FocusedWindow(pid: 10, window: 2)
        #expect(try see(r, picture()).fence?.focus == 0)
        #expect(r.capturer.lastSent == -1)  // so the next goes out at once, changed or not
        // ...the next one shows it.
        #expect(try see(r, picture()).fence?.focus == 1)
    }

    @Test func withoutAFenceFramesCarryNothingAndNothingIsRefused() async throws {
        for word in [nil, "off"] as [String?] {
            let r = rig(fence: word)
            #expect(r.capturer.fence == nil)
            let f = try see(r, picture())
            #expect(f.fence == nil && f.meta.frame_gen_id == nil)
            try see(r, picture([CGRect(x: 600, y: 350, width: 100, height: 100)]))
            #expect(try await run(r, "click 640 400", on: f).ok)
            #expect(!r.log.value.contains { $0.hasPrefix("[FENCE") })
        }
    }

    @Test func guideAndTheGrayTestFramesHaveNoFence() {
        #expect(rig(.guide).session.fence.mode == .off)
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        cfg.captureEnabled = false
        cfg.blankFrames = true
        let s = ClientSession(config: cfg)
        var created = SessionCreated(session: "s_1", brain: "b")
        created.fence = "on"
        _ = s.created(created)
        s.close()
        #expect(s.fence.mode == .off)
    }

    // MARK: Commands (dry-run takes the whole path)

    @Test func anUnchangedScreenPasses() async throws {
        let r = rig()
        let f = try see(r, picture())
        let out = try await run(r, "click 640 400", on: f)
        #expect(out.ok && out.via == "dry-run" && !out.planned.isEmpty)
        #expect(r.log.value.contains("[FENCE PASS] action=click cmd_gen=1 cur_gen=1 cmd_focus=0 cur_focus=0"))
    }

    @Test func aNewFrameRefusesTheClickAndLetsTypingThrough() async throws {
        let r = rig()
        let f = try see(r, picture())
        let now = try see(r, picture([CGRect(x: 600, y: 350, width: 100, height: 100)]))
        let click = try await run(r, "click 640 400", on: f)
        #expect(!click.ok && click.error == "fence_rejected: target_changed" && click.planned.isEmpty)
        #expect(r.log.value.contains("[FENCE REJECT] action=click cmd_gen=1 cur_gen=2 cmd_focus=0 cur_focus=0 reason=target_changed"))
        #expect(try await run(r, #"type "hello""#, on: f).ok)
        #expect(try await run(r, "scroll 640 400 0 -300", on: f).ok)
        #expect(try await run(r, "click 640 400", on: now).ok)
        #expect(!r.log.value.contains { $0.hasPrefix("[FENCE") && $0.contains("hello") })
    }

    @Test func aWindowThatOpenedSinceTheLastFrameRefusesEverything() async throws {
        // No new frame yet: the window is read right before the line runs.
        let r = rig()
        let f = try see(r, picture())
        r.window.value = FocusedWindow(pid: 77, window: 5)
        for line in ["click 640 400", #"type "secret words""#, "press return", "scroll 640 400 0 -300"] {
            #expect(try await run(r, line, on: f).error == "fence_rejected: window_changed", "\(line)")
        }
        #expect(try await run(r, "wait 1", on: f).ok)
        #expect(try await run(r, "release all", on: f).ok)
        #expect(!r.log.value.contains { $0.hasPrefix("[FENCE") && $0.contains("secret") })
    }

    @Test func theRefusalTellsTheBrainTheNewestGenerations() async throws {
        let r = rig()
        let f = try see(r, picture())
        r.window.value = FocusedWindow(pid: 77, window: 5)
        try await run(r, "click 640 400", on: f)
        let sent = try #require(r.sent.value.last { $0.type == EventType.commandResults })
        let result = try #require(try sent.payload(CommandResults.self).results.first)
        #expect(!result.ok && result.error == "fence_rejected: window_changed")
        guard case .object(let o)? = result.observed else { Issue.record("no observed"); return }
        #expect(o["fence"] == ["reason": "window_changed", "frame_gen_id": 2, "focus_gen_id": 1])
    }

    @Test func aLineWithoutGenerationsIsRefused() async throws {
        let r = rig()
        let f = try see(r, picture())
        #expect(try await run(r, "click 640 400", on: f, stamped: false).error == "fence_rejected: no_generation")
    }

    @Test func aRefusalAsksForAFreshFrameAtOnce() async throws {
        let r = rig()
        let f = try see(r, picture())
        let asked = Box(0), pb = try picture()
        r.capturer.snapshot = { _, answer in asked.value += 1; answer(pb) }
        r.capturer.lastCallback = r.session.clock.now()  // the stream is not quiet: no heartbeat is due
        r.window.value = FocusedWindow(pid: 77, window: 5)
        let refused = try await run(r, "click 640 400", on: f)
        r.capturer.queue.sync {}
        r.capturer.queue.sync {}
        #expect(asked.value == 1 && r.frames.value.count == 2)
        // It shows the screen as it was at the refusal, so a plan made on it runs.
        let fresh = try #require(r.frames.value.last)
        #expect(fresh.fence == refused.fence?.now)
        #expect(try await run(r, "click 640 400", on: fresh).ok)
    }

    // MARK: Whose input

    @Test func eventsFreefallPostedNeverCountAndTheUsersDo() {
        let r = rig(.drive)
        let tap = UserInputTap(clock: r.session.clock)
        tap.onUserInput = { r.session.userTouched() }
        r.session.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Working"]))
        for kind in [ObservedInput.Kind.keyDown, .mouseDown, .scroll] {
            tap.handle(ObservedInput(kind: kind, userData: Freefall.eventTag, time: 1))
        }
        #expect(r.session.fence.frameGenID == 0 && r.session.fence.focusGenID == 0)
        for (i, kind) in [ObservedInput.Kind.keyDown, .mouseDown, .scroll].enumerated() {
            tap.handle(ObservedInput(kind: kind, time: 2 + Double(i)))
            #expect(r.session.fence.focusGenID == UInt64(i + 1) && r.session.fence.frameGenID == UInt64(i + 1))
        }
        tap.handle(ObservedInput(kind: .mouseMove, time: 9, x: 1, y: 1))
        #expect(r.session.fence.focusGenID == 3)
    }

    @Test func answeringAConfirmationOrWorkingBesideBackgroundIsNoTakeover() {
        let r = rig(.drive)
        r.session.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        r.session.userTouched()
        #expect(r.session.fence.focusGenID == 0)
        let b = rig(.background)
        b.session.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Working"]))
        b.session.userTouched()
        #expect(b.session.fence.focusGenID == 0)
    }

    @Test func theUsersClickRefusesWhatWasPlannedBeforeIt() async throws {
        let r = rig()
        let f = try see(r, picture())
        r.session.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Thinking"]))
        r.session.userTouched()
        #expect(try await run(r, #"type "x""#, on: f).error == "fence_rejected: user_input")
    }

    // MARK: Freefall's own actions (Drive with a recording poster)

    @Test func theWholePlanRunsWhenOnlyItsOwnActionsChangeTheScreen() async throws {
        let r = rig(.drive)
        let f = try see(r, picture())
        #expect(try await run(r, "click 300 300", on: f).ok)
        // The box it ticked, and a window of the same app that took the focus.
        try see(r, picture([CGRect(x: 290, y: 290, width: 20, height: 20)]))
        r.window.value = FocusedWindow(pid: 10, window: 2)
        #expect(try await run(r, "click 300 340", on: f).ok)
        #expect(try await run(r, "press tab", on: f).ok)
        #expect(!r.poster.log.isEmpty && r.session.fence.focusGenID == 0)
    }

    @Test func aRefusedLinePostsNothing() async throws {
        let r = rig(.drive)
        let f = try see(r, picture())
        r.window.value = FocusedWindow(pid: 77, window: 5)  // not after an action of ours
        for line in ["click 300 300", "drag 300 300 400 400", "press return", "hold shift"] {
            #expect(try await run(r, line, on: f).error == "fence_rejected: window_changed", "\(line)")
        }
        #expect(r.poster.log.isEmpty)
    }

    @Test func aDragDrawnWithTheHeldMouseIsOneAction() async throws {
        let r = rig(.drive)
        let f = try see(r, picture())
        #expect(try await run(r, "move 300 300", on: f).ok)
        #expect(try await run(r, "hold mouse", on: f).ok)
        #expect(try await run(r, "move 500 300", on: f).ok)
        // The stroke appears along the way, not only at its ends.
        try see(r, picture([CGRect(x: 300, y: 295, width: 200, height: 10)]))
        #expect(try await run(r, "move 500 500", on: f).ok)
        #expect(try await run(r, "release mouse", on: f).ok)
        #expect(try await run(r, "click 400 320", on: f).ok)
    }

    @Test func holdMouseIsCheckedWhereThePointerWasMoved() async throws {
        let r = rig(.drive)
        let f = try see(r, picture())
        #expect(try await run(r, "move 300 300", on: f).ok)
        r.poster.clear()
        try await Task.sleep(nanoseconds: 1_100_000_000)  // past what our own move may change under it
        try see(r, picture([CGRect(x: 200, y: 200, width: 300, height: 300)]))
        #expect(try await run(r, "hold mouse", on: f).error == "fence_rejected: target_changed")
        #expect(r.poster.log.isEmpty)
    }

    // MARK: The window input goes to

    @Test func theInputWindowIsTheModalOrTheFrontNormalOne() {
        func row(_ number: Int, pid: Int = 10, layer: Int = 0, w: Double = 800, h: Double = 600, alpha: Double = 1) -> [String: Any] {
            [kCGWindowNumber as String: number, kCGWindowOwnerPID as String: pid, kCGWindowLayer as String: layer,
             kCGWindowAlpha as String: alpha, kCGWindowBounds as String: ["X": 0.0, "Y": 0.0, "Width": w, "Height": h]]
        }
        #expect(Apps.inputWindow([row(9, pid: 11), row(1), row(2)], pid: 10) == 1)
        #expect(Apps.inputWindow([row(3, layer: 3), row(4, w: 300, h: 20), row(5, alpha: 0), row(1)], pid: 10) == 1)
        #expect(Apps.inputWindow([row(3, layer: 3), row(1), row(8, layer: 8, w: 400, h: 150)], pid: 10) == 8)
        #expect(Apps.inputWindow([row(9, pid: 11)], pid: 10) == nil)
    }

    // MARK: End to end

    nonisolated static var e2e: Bool { ProcessInfo.processInfo.environment["FREEFALL_E2E_FENCE"] == "1" && BrainProcessTests.hasVenv }

    /// The real brain (scripted planner, no model, no key) over a real
    /// WebSocket, in dry-run: a dialog opens while the model thinks. Its first
    /// plan is refused, the rest of that reply never comes, and the plan made
    /// on the next frame runs. Pictures and the focused window are made here.
    ///
    ///   FREEFALL_E2E_FENCE=1 app/scripts/test.sh --filter FrameFenceClientTests
    @Test(.enabled(if: FrameFenceClientTests.e2e)) func aDialogWhileTheModelThinksCostsOneReplan() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("freefall-fence-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let script = dir.appendingPathComponent("script.txt")
        try "click 640 400\ntype \"old plan\"\n---\nclick 200 200\ndone \"closed the dialog\"\n".write(to: script, atomically: true, encoding: .utf8)
        let port = BrainProcessTests().freePort()
        let brain = Process()
        brain.executableURL = URL(fileURLWithPath: BrainProcessTests.venvPython)
        brain.arguments = ["-c", "import sys; from freefall.cli import main; sys.exit(main())",
                           "serve", "--port", String(port), "--provider", "fake:scripted", "--decider", "local", "--stt", "off"]
        var env = ProcessInfo.processInfo.environment.filter { !$0.key.hasSuffix("_API_KEY") }
        env["PYTHONPATH"] = BrainProcessTests.root + "/src"
        env["FREEFALL_FAKE_SCRIPT_FILE"] = script.path
        env["FREEFALL_FAKE_TTFT_MS"] = "600"
        brain.environment = env
        brain.standardOutput = FileHandle.nullDevice
        brain.standardError = FileHandle.nullDevice
        try brain.run()
        defer { brain.terminate() }

        func wait(_ timeout: Double, _ cond: () -> Bool) async throws {
            let end = Date().addingTimeInterval(timeout)
            while !cond() && Date() < end { try await Task.sleep(nanoseconds: 10_000_000) }
            #expect(cond())
        }
        try await wait(20) { BrainProcess.listening(host: "127.0.0.1", port: port) }
        var cfg = SessionConfig()
        cfg.brainURL = URL(string: "ws://127.0.0.1:\(port)/v1/session")!
        cfg.mode = .dryRun
        cfg.captureEnabled = false
        cfg.inputTap = false
        let s = ClientSession(config: cfg, poster: RecordingPoster())
        let window = Box<FocusedWindow?>(FocusedWindow(pid: 10, window: 1))
        s.focusProbe = { window.value }
        var connected = false, thinking = false, state = ""
        var log = [String](), lines = [String]()
        s.events.connected = { _ in connected = true }
        s.events.label = { if $0.label == "Thinking" { thinking = true } }
        s.events.task = { state = $0.state }
        s.events.log = { log.append($0) }
        s.events.commandDone = { c, _ in lines.append(c.line) }
        s.start()
        defer { s.close() }
        try await wait(5) { connected }

        let plain = try picture(), dialog = try picture([CGRect(x: 440, y: 250, width: 400, height: 300)])
        let c = s.newCapturer()
        c.display = area
        c.fullDisplay = area
        c.secureFields = { _ in .mask([]) }
        c.passwordManagerWindows = { [] }
        c.snapshot = { _, answer in answer(window.value?.window == 1 ? plain : dialog) }
        s.capturer = c
        c.queue.sync { c.process(plain, status: nil, displayTime: nil, captured: nil) }
        try await Task.sleep(nanoseconds: 200_000_000)
        s.sendText("close the dialog")
        try await wait(5) { thinking }
        try await Task.sleep(nanoseconds: 200_000_000)
        window.value = FocusedWindow(pid: 10, window: 2)  // no frame shows it yet
        try await wait(10) { state == "done" || state == "stopped" }

        let fence = log.filter { $0.hasPrefix("[FENCE") }
        print("fence e2e:", fence.joined(separator: "\n           "), separator: " ")
        #expect(state == "done" && lines == ["click 640 400", "click 200 200", "done \"closed the dialog\""])
        #expect(fence.count == 2 && fence.first?.hasPrefix("[FENCE REJECT] action=click") == true
            && fence.first?.hasSuffix("reason=window_changed") == true && fence.last?.hasPrefix("[FENCE PASS] action=click") == true)
        #expect(s.executor.postedCount == 0)
    }
}
