import Foundation
import Testing
@testable import FreefallClient
import FreefallCore

/// Offline. The socket delegate marks the transport open without connecting.
@MainActor
struct CaptureWaitTests {
    func session(_ ms: Int, queued: Bool = false) -> (ClientSession, URLSession) {
        let (s, _) = FlightDispatchTests().session()
        let local = URLSession(configuration: .ephemeral)
        s.connection.urlSession(local, webSocketTask: local.webSocketTask(with: s.config.brainURL), didOpenWithProtocol: nil)
        s.capturer = s.newCapturer()
        s.lastFrameSeq = 1
        s.queue = [WireCommand(cmdID: "timer", line: "wait \(ms)", frameSeq: 1, mode: "dry-run")]
        if queued { s.queue.append(WireCommand(cmdID: "old", line: "click 100 80", frameSeq: 1, mode: "dry-run")) }
        s.pump()
        return (s, local)
    }

    func freshFrame(_ s: ClientSession, _ seq: UInt32 = 2) {
        s.cancelCaptureRestart()
        s.capturer = s.newCapturer()
        s.sendFrame(CapturedFrame(jpeg: Data([1]), seq: seq, ts: 1, width: 160, height: 120,
                                  display: SecureFieldMaskTests.area, changedRect: nil))
    }

    @Test func elapsedWaitNeedsTheNewPicture() async throws {
        let (s, local) = session(1)
        defer { s.close(); local.invalidateAndCancel() }
        var completed: [String] = []
        var cancellations = 0
        s.events.commandDone = { cmd, out in
            #expect(out.ok && s.connection.sentFrames == 1)
            completed.append(cmd.cmd_id)
        }
        s.connection.sentTap = { e in if e.type == EventType.inputNack { cancellations += 1 } }
        s.captureStopped(try #require(s.capturer))
        s.cancelCaptureRestart()
        s.heldFrames(.focusedUnknown, since: s.clock.now())
        try await Task.sleep(nanoseconds: 30_000_000)
        #expect(completed.isEmpty && s.busy && s.latest == nil && cancellations == 0)
        freshFrame(s)
        freshFrame(s, 3)
        #expect(completed == ["timer"] && !s.busy && cancellations == 0)
        #expect(s.recovery.rejects(1) && !s.recovery.rejects(2))
    }

    @Test func newPictureDoesNotSkipTheRemainingWait() async throws {
        let (s, local) = session(80)
        defer { s.close(); local.invalidateAndCancel() }
        var results = 0
        s.events.commandDone = { _, out in if out.ok { results += 1 } }
        s.captureStopped(try #require(s.capturer), error: CaptureInterruption.display)
        freshFrame(s)
        #expect(s.busy && results == 0)
        await FlightDispatchTests().waitUntil { results == 1 }
        #expect(results == 1 && !s.busy)
    }

    @Test func aQueuedClickStillCancelsTheBatch() throws {
        let (s, local) = session(5000, queued: true)
        defer { s.close(); local.invalidateAndCancel() }
        var cancelled = false
        s.connection.sentTap = { e in if e.type == EventType.inputNack { cancelled = true } }
        s.captureStopped(try #require(s.capturer))
        freshFrame(s)
        #expect(cancelled && !s.inputUnfinished && !s.busy && s.executor.postedCount == 0)
    }

    @Test func aWaitWithHeldInputStillReleasesIt() throws {
        let (s, local) = session(5000)
        defer { s.close(); local.invalidateAndCancel() }
        _ = s.simulation.execute(.hold(key: "shift"), mapping: nil)
        _ = s.simulation.execute(.holdMouse(button: .left), mapping: nil)
        #expect(!s.simulation.held.isEmpty)
        s.captureStopped(try #require(s.capturer))
        #expect(s.simulation.held.isEmpty && !s.inputUnfinished && s.recovery.wait == nil)
    }

    @Test(arguments: ["escape", "sharing", "permission", "timeout", "close", "takeover", "paused"])
    func aLateFrameCannotCompleteACancelledWait(_ reason: String) async throws {
        let (s, local) = session(1)
        defer { s.close(); local.invalidateAndCancel() }
        var completed = false
        s.events.commandDone = { _, _ in completed = true }
        let c = try #require(s.capturer)
        s.captureStopped(c)
        s.cancelCaptureRestart()
        await FlightDispatchTests().waitUntil { s.recovery.wait == .elapsed }
        try #require(s.recovery.wait == .elapsed)
        switch reason {
        case "escape": s.userStop()
        case "sharing": s.userStoppedSharing(c)
        case "permission": s.captureStartFailed(c, error: CaptureInterruption.display, permitted: false)
        case "timeout": s.expireWait("timer")
        case "close": s.close()
        case "takeover": s.userInput(.interrupt)
        default: s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": .string("Paused")]))
        }
        #expect(!s.busy && !s.inputUnfinished && s.recovery.wait == nil)
        if !s.closed && !s.sharingStoppedByUser { freshFrame(s) }
        #expect(!completed && s.executor.postedCount == 0)
    }
}
