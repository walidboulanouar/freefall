import CoreGraphics
import CoreVideo
import ScreenCaptureKit
import Testing
@testable import FreefallClient
@testable import FreefallCore

/// Uses only synthetic buffers and dry-run commands.
struct CaptureRecoveryTests {
    @Test func aHungSnapshotCannotKeepADeadStreamAlive() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 2, answer: false)
        var stops = 0
        c.onStop = { _ in stops += 1 }
        c.quietTick()
        #expect(c.snapshotPending && box.asked == 1)
        c.lastCallback = -20
        c.lastSent = -20
        c.quietTick()
        #expect(stops == 1)
        box.pending?(try SecureFieldMaskTests.white())
        c.queue.sync {}
        #expect(box.frames.isEmpty)
    }

    @Test func disappearingDisplayWithoutAStopCallback() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 2)
        var stops = 0
        c.onStop = { _ in stops += 1 }
        c.displays = { [] }
        c.quietTick()
        c.queue.sync {}
        #expect(stops == 1 && box.asked == 0 && box.frames.isEmpty)
    }

    @MainActor @Test func oldCommandsAndElementsCannotCrossARecovery() async throws {
        let (s, _) = FlightDispatchTests().session()
        defer { s.close() }
        let c = s.newCapturer()
        s.capturer = c
        s.lastFrameSeq = 1
        s.history.record(seq: 1, ts: s.clock.now(), changedRect: nil)
        var info = AXElementInfo(role: "AXButton", title: "Send", x: 880, y: 490, w: 40, h: 20)
        info.n = 1
        let snap = ElementSnapshot(role: "AXButton", name: "Send", frame: [880, 490, 40, 20], enabled: true, pid: 1)
        let table = s.tables.add([ElementEntry(info: info, actionable: true, snapshot: snap, ref: AXNode.application(pid: 1))])
        s.queue = [WireCommand(cmdID: "queued", line: "click 100 80", frameSeq: 1, mode: "dry-run")]
        s.frameMenuItems[1] = [(rect: CGRect(x: 80, y: 60, width: 60, height: 40), title: "Dark")]
        s.captureStopped(c)
        #expect(s.queue.isEmpty && s.latest == nil && s.frames.isEmpty && s.history.entries.isEmpty)
        #expect(s.frameMenuItems.isEmpty && s.menuSnapshots.isEmpty)  // menu positions from the old screen
        #expect(s.tables.lookup(table: table, n: 1) == nil)
        s.cancelCaptureRestart()
        s.capturer = s.newCapturer()
        s.captureRecovered()
        s.latest = Displays.mapping(for: FlightDispatchTests.display)
        s.frames[2] = s.latest
        var results: [ExecOutcome] = []
        s.events.commandDone = { _, out in results.append(out) }
        s.queue = [
            WireCommand(cmdID: "old", line: "click 100 80", frameSeq: 1, mode: "dry-run"),
            WireCommand(cmdID: "drag", line: "drag 10 10 100 80", frameSeq: 1, mode: "dry-run"),
            WireCommand(cmdID: "element", line: "press #1", frameSeq: 1, mode: "dry-run",
                        element: .init(table: table, n: 1)),
            WireCommand(cmdID: "fresh", line: "click 100 80", frameSeq: 2, mode: "dry-run"),
        ]
        s.pump()
        await FlightDispatchTests().waitUntil { results.count == 4 }
        try #require(results.count == 4)
        #expect(results[0].error == "stale_target" && results[1].error == "stale_target")
        #expect(results[2].error == "stale_target")
        #expect(results[3].ok && results[3].via == "dry-run" && s.executor.postedCount == 0)
    }

    @Test func unchangedOrHeldImagesProveTheStreamIsAlive() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 20)
        let pb = try SecureFieldMaskTests.white()
        c.secureFields = { _ in .hold(.focusedUnknown) }
        c.process(pb, status: .complete, displayTime: nil, captured: nil)
        #expect(c.lastCallback >= 0)
        c.quietTick()
        #expect(c.canSendFrames && box.frames.isEmpty && box.asked == 0)
        c.lastCallback = -20
        c.process(pb, status: .idle, displayTime: nil, captured: nil)
        #expect(c.lastCallback >= 0 && box.frames.isEmpty)
        c.secureFields = { _ in .mask([]) }
        c.process(pb, status: .complete, displayTime: nil, captured: nil)
        #expect(box.frames.count == 1 && c.canSendFrames)
    }
}

extension CaptureRecoveryTests {
    @Test func aSingleGoodCallbackDuringAHungRequestDoesNotDisableRecovery() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 2, answer: false)
        c.quietTick()
        c.process(try SecureFieldMaskTests.white(), status: .complete, displayTime: nil, captured: nil)
        #expect(c.snapshotPending && box.frames.count == 1)
        c.lastCallback = -20
        c.quietTick()
        #expect(!c.canSendFrames && box.asked == 1)
    }

    @Test func invalidSamplesAndFailedSnapshotsCannotFakeProgress() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 2)
        c.snapshot = { _, done in done(nil) }
        c.quietTick()
        c.queue.sync {}
        c.lastCallback = -20
        c.regionSince = 100
        let pb = try SecureFieldMaskTests.white()
        c.process(pb, status: .complete, displayTime: 50, captured: nil)
        #expect(c.lastCallback == -20)
        c.quietTick()
        #expect(!c.canSendFrames && box.frames.isEmpty)
    }

    @Test func aFreshSnapshotAndAStillStreamBothCount() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 2)
        c.quietTick()
        c.queue.sync {}
        #expect(box.frames.count == 1 && c.lastCallback >= 0)
        let pb = try SecureFieldMaskTests.white()
        for _ in 0..<4 {
            c.lastCallback = -20
            c.lastSent = -20
            c.process(pb, status: .idle, displayTime: nil, captured: nil)
            c.quietTick()
        }
        #expect(c.canSendFrames && box.frames.count == 5 && box.asked == 1)
    }

    @Test func aLostFilterUpdateCannotBlockAllFutureCapture() throws {
        let (c, box) = try QuietStreamTests().capturer(quiet: 1)
        c.regionPending = true
        c.regionBegan = -20
        c.quietTick()
        #expect(!c.canSendFrames && box.asked == 0)
    }

    @Test func chooseASurvivingDisplayOnlyWhenNecessary() {
        var recovery = CaptureRecovery()
        let old = SecureFieldMaskTests.area
        let other = DisplayGeometry(id: 99, x: 0, y: 0, widthPt: 800, heightPt: 600, scale: 1)
        recovery.previousDisplay = old.id
        #expect(recovery.selectDisplay([old, other], pointer: .zero) == old.id)
        #expect(recovery.selectDisplay([other], pointer: .zero) == other.id)
        #expect(recovery.selectDisplay([], pointer: .zero) == nil)
        var cfg = SessionConfig()
        cfg.capture.displayID = 9999
        let session = ClientSession(config: cfg)
        session.recovery = recovery
        #expect(session.configCapture().displayID == 9999)
    }

    @MainActor @Test func privateRetryKeepsTheOriginalProcessAndSequence() {
        var cfg = SessionConfig()
        cfg.captureMode = .app
        cfg.targetApp = "Fixture"
        let s = ClientSession(config: cfg)
        let c = s.newCapturer()
        let id = ProcessIdentity(pid: 88, startSec: 100, startUsec: 2)
        c.bound = id
        s.capturer = c
        s.lastFrameSeq = 4107
        s.captureStopped(c)
        let new = s.newCapturer()
        #expect(new.options.guardsFrames && new.options.targetApp == "Fixture" && new.seq == 4107)
        #expect(new.acceptsProcess(id))
        #expect(!new.acceptsProcess(ProcessIdentity(pid: id.pid, startSec: 101, startUsec: 2)))
        s.cancelCaptureRestart()
        s.capturer = new
        s.captureStopped(c, error: CaptureRestartTests.userStopped)
        #expect(!new.stopped && !s.sharingStoppedByUser && s.captureRestart == nil)
        s.close()
        #expect(s.captureRestart == nil)
    }
}

extension CaptureRecoveryTests {
    @MainActor @Test func aReplacedStreamCannotClearTheHoldOrPublishALateFrame() async {
        var config = SessionConfig()
        config.mode = .dryRun
        let s = ClientSession(config: config)
        let old = s.newCapturer()
        s.capturer = old
        s.lastFrameSeq = 10
        let f = CapturedFrame(jpeg: Data([1]), seq: 11, ts: 1, width: 160, height: 120,
                              display: SecureFieldMaskTests.area, changedRect: nil)
        old.onFrame(f)
        old.streamStopped(CaptureInterruption.display)
        // Drain both queued callbacks in order. Polling can resume after
        // the one-second restart has already run on a busy test machine.
        await withCheckedContinuation { wait in
            DispatchQueue.main.async {
                #expect(s.recovery.waitingSince != nil && s.lastScreenFrameAt == nil)
                #expect(s.captureRestart != nil && s.restartsCapture(old))
                s.cancelCaptureRestart()
                wait.resume()
            }
        }
        let replacement = s.newCapturer()
        s.capturer = replacement
        old.onFrame(f)
        old.streamStopped(CaptureRestartTests.userStopped)
        await withCheckedContinuation { wait in DispatchQueue.main.async { wait.resume() } }
        #expect(s.lastScreenFrameAt == nil && s.lastFrameSeq == 10)
        #expect(s.captureRestart == nil && s.recovery.rejects(11))
        s.close()
    }

    @MainActor @Test func aReleasedFrameClearsTheHoldBeforeTheImageIsSent() {
        var config = SessionConfig()
        config.mode = .dryRun
        config.inputTap = false
        let s = ClientSession(config: config)
        // The delegate just flips the transport's open flag. Never resume the task.
        let local = URLSession(configuration: .ephemeral)
        s.connection.urlSession(local, webSocketTask: local.webSocketTask(with: config.brainURL), didOpenWithProtocol: nil)
        defer { s.close(); local.invalidateAndCancel() }
        var holds: [Bool] = []
        s.connection.sentTap = { e in
            if e.type == EventType.clientState, let state = try? e.payload(ClientState.self) {
                holds.append(state.frames_held != nil)
            }
        }
        let c = s.newCapturer()
        s.capturer = c
        s.lastFrameSeq = 19
        s.captureStopped(c, error: CaptureInterruption.silent)
        #expect(holds.last == true && s.recovery.rejects(20))
        #expect(s.captureRestart != nil && s.restartsCapture(c))
        s.cancelCaptureRestart()
        let replacement = s.newCapturer()
        s.capturer = replacement
        let f = CapturedFrame(jpeg: Data([1]), seq: replacement.seq + 1, ts: 1, width: 160, height: 120,
                              display: SecureFieldMaskTests.area, changedRect: nil)
        s.sendFrame(f)
        #expect(holds.last == false && s.connection.sentFrames == 1)
        #expect(s.lastFrameSeq == 20 && !s.recovery.rejects(20) && s.recovery.rejects(19))
        #expect(s.captureRestart == nil)
        s.publishTable(seq: 19, mapping: f.mapping, entries: [], truncated: false)
        #expect(s.tables.latest == nil)
        s.publishTable(seq: 20, mapping: f.mapping, entries: [], truncated: false)
        #expect(s.tables.latest != nil)
    }

    @MainActor @Test func aFailedOrTimedOutTeardownNeverReopensSharing() {
        let s = ClientSession(config: SessionConfig())
        defer { s.close() }
        let c = s.newCapturer()
        s.capturer = c
        var errors: [String] = []
        s.events.error = { errors.append($0.code) }
        s.recovery.phase = .retiring
        s.finishRetirement(of: c, reason: .silent, stopped: false)
        s.finishRetirement(of: c, reason: .silent, stopped: true)
        s.captureStopped(c)
        s.screensWoke()
        #expect(errors == ["capture_stopped"] && s.captureRestart == nil)
    }

    @MainActor @Test func userStopWinsWhileAStalledStreamIsRetiring() {
        let s = ClientSession(config: SessionConfig())
        defer { s.close() }
        let c = s.newCapturer()
        s.capturer = c
        s.recovery.phase = .retiring
        s.captureStopped(c, error: CaptureRestartTests.userStopped)
        s.finishRetirement(of: c, reason: .display, stopped: true)
        s.screensWoke()
        #expect(s.sharingStoppedByUser && c.stopped && s.captureRestart == nil)
    }
}

extension CaptureRecoveryTests {
    @MainActor @Test func unsequencedCommandsResumeOnlyAfterAFreshFrame() async throws {
        var config = SessionConfig()
        config.mode = .dryRun
        config.inputTap = false
        let s = ClientSession(config: config)
        let local = URLSession(configuration: .ephemeral)
        s.connection.urlSession(local, webSocketTask: local.webSocketTask(with: config.brainURL), didOpenWithProtocol: nil)
        defer { s.close(); local.invalidateAndCancel() }
        let old = s.newCapturer()
        s.capturer = old
        s.lastFrameSeq = 19
        s.captureStopped(old)
        s.cancelCaptureRestart()
        s.capturer = s.newCapturer()
        var results: [ExecOutcome] = []
        s.events.commandDone = { _, out in results.append(out) }
        s.queue = [WireCommand(cmdID: "waiting", line: "wait 10", frameSeq: nil, mode: "dry-run")]
        s.pump()
        #expect(results.first?.error == "stale_target")

        s.sendFrame(CapturedFrame(jpeg: Data([1]), seq: 20, ts: 1, width: 160, height: 120,
                                  display: SecureFieldMaskTests.area, changedRect: nil))
        s.queue = [
            WireCommand(cmdID: "ready", line: "wait 10", frameSeq: nil, mode: "dry-run"),
            WireCommand(cmdID: "old", line: "click 100 80", frameSeq: 19, mode: "dry-run"),
        ]
        s.pump()
        await FlightDispatchTests().waitUntil { results.count == 3 }
        try #require(results.count == 3)
        #expect(results[1].ok && results[1].via == "noop")
        #expect(results[2].error == "stale_target" && s.executor.postedCount == 0)
    }

    /// Suspend start even if its Task is cancelled, like a late system callback.
    @MainActor private func hangRestart(_ s: ClientSession) async throws -> CheckedContinuation<Void, Never> {
        let old = s.newCapturer()
        old.bound = s.recovery.requiredProcess
        s.capturer = old
        s.lastFrameSeq = 19
        s.captureStopped(old)
        var pending: CheckedContinuation<Void, Never>?
        s.startStream = { _ in await withCheckedContinuation { pending = $0 } }
        s.startCapture()
        await FlightDispatchTests().waitUntil { pending != nil }
        return try #require(pending)
    }

    @MainActor @Test func aHungRestartReportsOnceAndCannotReopenSharing() async throws {
        let s = ClientSession(config: SessionConfig())
        defer { s.close() }
        var errors: [ErrorEvent] = []
        s.events.error = { errors.append($0) }
        let release = try await hangRestart(s)
        let attempt = try #require(s.capturer)
        #expect(s.recovery.rejects(nil) && s.recovery.rejects(20) && errors.isEmpty)
        let frame = CapturedFrame(jpeg: Data([1]), seq: 20, ts: 1, width: 160, height: 120,
                                  display: SecureFieldMaskTests.area, changedRect: nil)
        attempt.onFrame(frame)
        await withCheckedContinuation { wait in DispatchQueue.main.async { wait.resume() } }
        #expect(s.lastScreenFrameAt == nil && s.recovery.rejects(nil))
        // Fire the actual deadline on the main queue without sleeping.
        s.captureStartTimeout?.perform()
        #expect(errors == [ErrorEvent(code: "capture_start", message: "Screen capture restart timed out. Reconnect to share again.")])
        #expect(attempt.stopped && !s.capturing && s.recovery.waitingSince == nil)

        release.resume()
        attempt.onFrame(frame)
        s.captureStartFailed(attempt, error: CaptureRestartTests.gone, permitted: true)
        s.captureStopped(attempt, error: CaptureRestartTests.userStopped)
        s.screensWoke()
        s.startCapture()
        await withCheckedContinuation { wait in DispatchQueue.main.async { wait.resume() } }
        #expect(s.lastScreenFrameAt == nil && s.lastFrameSeq == 19)
        #expect(errors.count == 1 && s.captureRestart == nil && s.captureStartTimeout == nil)
        #expect(s.capturer === attempt && s.recovery.rejects(nil) && s.recovery.rejects(20))
    }

    @MainActor @Test func currentTargetExitAfterStopStillAllowsPrivateRetry() async throws {
        var config = SessionConfig()
        config.captureMode = .app
        config.targetApp = "Fixture"
        let s = ClientSession(config: config)
        defer { s.close() }
        s.startStream = { _ in }
        s.startCapture()
        let current = try #require(s.capturer)
        #expect(s.capturing && s.captureStartTimeout == nil)
        // boundAlive stops the source before reporting the exit.
        current.stop()
        current.onError?("capture stopped: the target app exited")
        await withCheckedContinuation { wait in DispatchQueue.main.async { wait.resume() } }
        #expect(!s.capturing)
    }

    @MainActor @Test func aPrivacyHoldOutlivesACompletedStart() async throws {
        let s = ClientSession(config: SessionConfig())
        defer { s.close() }
        var errors: [String] = []
        s.events.error = { errors.append($0.code) }
        let release = try await hangRestart(s)
        let timeout = try #require(s.captureStartTimeout)
        s.heldFrames(.focusedUnknown, since: s.clock.now())
        release.resume()
        await FlightDispatchTests().waitUntil { s.captureStartTimeout == nil }
        #expect(timeout.isCancelled)
        timeout.perform()
        #expect(s.capturing && errors.isEmpty && s.recovery.rejects(nil) && s.recovery.rejects(20))
    }

    @MainActor @Test(arguments: [true, false])
    func closingOrStoppingSharingCancelsTheDeadline(close: Bool) async throws {
        let s = ClientSession(config: SessionConfig())
        defer { if !close { s.close() } }
        var errors: [String] = []
        s.events.error = { errors.append($0.code) }
        let release = try await hangRestart(s)
        let timeout = try #require(s.captureStartTimeout)
        let attempt = try #require(s.capturer)
        if close { s.close() } else { s.captureStopped(attempt, error: CaptureRestartTests.userStopped) }
        release.resume()
        timeout.perform()
        s.screensWoke()
        #expect(timeout.isCancelled && attempt.stopped && s.captureRestart == nil)
        #expect(errors == (close ? [] : ["capture_stopped"]))
    }

    @MainActor @Test func aRestartTimingOutAsleepRetriesOnlyOnWakeWithTheSamePrivateTarget() async throws {
        var config = SessionConfig()
        config.captureMode = .app
        config.targetApp = "Fixture"
        let s = ClientSession(config: config)
        let local = URLSession(configuration: .ephemeral)
        s.connection.urlSession(local, webSocketTask: local.webSocketTask(with: config.brainURL), didOpenWithProtocol: nil)
        defer { s.close(); local.invalidateAndCancel() }
        let id = ProcessIdentity(pid: 88, startSec: 100, startUsec: 2)
        s.recovery.requiredProcess = id
        var errors: [String] = []
        s.events.error = { errors.append($0.code) }
        let release = try await hangRestart(s)
        let attempt = try #require(s.capturer)
        s.screensAsleep = true
        s.captureStartTimeout?.perform()
        #expect(attempt.stopped && !s.capturing && s.captureRestart == nil && errors.isEmpty)
        s.startStream = { _ in }
        s.screensWoke()
        let awake = try #require(s.capturer)
        #expect(awake !== attempt && awake.options.guardsFrames && awake.acceptsProcess(id))
        #expect(!awake.acceptsProcess(ProcessIdentity(pid: id.pid, startSec: 101, startUsec: 2)))
        release.resume()
        await FlightDispatchTests().waitUntil { s.captureStartTimeout == nil }
        #expect(s.capturing && errors.isEmpty && s.recovery.rejects(nil))
    }
}
