import CoreGraphics
import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

@Suite struct PlanningTakeoverTests {
    @MainActor @Test func stopPendingPlanningBeforeTheFirstCommand() {
        var cfg = SessionConfig()
        cfg.mode = .drive
        cfg.driveConsent = true
        cfg.captureEnabled = false
        let session = ClientSession(config: cfg)
        session.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Thinking"]))
        #expect(session.inFlight == nil && session.queue.isEmpty)
        session.userInput(.interrupt)
        #expect(session.connection.sentEvents == 1)
        session.userInput(.interrupt)
        #expect(session.connection.sentEvents == 1)
        session.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Paused"]))
        session.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Thinking"]))
        session.userInput(.interrupt)
        #expect(session.connection.sentEvents == 2)
    }

    @MainActor @Test func takeoverUsesTheExistingInputThresholdAndStopsLateCommands() {
        var config = SessionConfig()
        config.mode = .dryRun
        let s = ClientSession(config: config)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Thinking"]))
        #expect(s.acceptsTakeover)
        #expect(tap.handle(ObservedInput(kind: .keyDown, userData: Freefall.eventTag, time: 0)) == .ignore)
        for i in 0..<8 {
            tap.handle(ObservedInput(kind: .mouseMove, time: 0.01 * Double(i), x: 12 * Double(i), y: 0))
        }
        #expect(!s.acceptsTakeover && s.connection.sentEvents == 1)
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Working"]))
        s.handle(Envelope(type: EventType.commands, ts: 1,
                          data: ["cmds": [["cmd_id": "late", "line": "click 10 10", "mode": "dry-run"]]]))
        #expect(!s.acceptsTakeover && !s.busy && s.queue.isEmpty && s.connection.sentEvents == 1)
        s.handle(Envelope(type: EventType.labelUpdated, ts: 2, data: ["label": "Paused"]))
        #expect(!s.acceptsTakeover)
        s.handle(Envelope(type: EventType.labelUpdated, ts: 3, data: ["label": "Working"]))
        #expect(s.acceptsTakeover)
    }

    @MainActor @Test func typingDuringGuideBackgroundOrConfirmationDoesNotCancelTheTask() {
        for mode in InputMode.allCases {
            var config = SessionConfig()
            config.mode = mode
            let s = ClientSession(config: config)
            #expect(!s.acceptsTakeover)
            s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Thinking"]))
            #expect(s.acceptsTakeover == (mode == .dryRun || mode == .drive))
            s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Waiting for you"]))
            #expect(!s.acceptsTakeover)
            s.handle(Envelope(type: EventType.labelUpdated, ts: 2, data: ["label": "Listening"]))
            #expect(!s.acceptsTakeover)
        }
    }

    @MainActor @Test func pendingConfirmationSuppressesTakeover() {
        var cfg = SessionConfig()
        cfg.mode = .drive
        cfg.driveConsent = true
        cfg.captureEnabled = false
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Working"]))
        #expect(s.acceptsTakeover)
        overlay.model.requestConfirm(id: "c1", summary: "Press Return", countdown: 10)
        #expect(!s.acceptsTakeover)
        overlay.model.answerConfirm(false)
        #expect(overlay.model.confirm == nil)
    }

    @MainActor @Test func pendingConfirmationWithHeldInputStillTakesOverAndReleasesIt() {
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Working"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        #expect(overlay.model.confirm != nil)
        // Planning alone with a pending confirmation stays inactive...
        #expect(!s.acceptsTakeover)
        // ...but held input still lets physical input halt and release it.
        #expect(s.executor.execute(.hold(key: "shift"), mapping: nil).ok)
        #expect(s.executor.held.names == ["shift"])
        #expect(s.acceptsTakeover)
        let decision = tap.handle(ObservedInput(kind: .keyDown, keyCode: 0, time: 1))
        #expect(decision == .interrupt)
        #expect(s.executor.held.isEmpty)
        #expect(s.connection.sentEvents == 1)
        #expect(!s.acceptsTakeover)
    }

    @MainActor @Test func pendingConfirmationWhileBusyStillTakesOverAndHalts() {
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        #expect(overlay.model.confirm != nil)
        s.handle(Envelope(type: EventType.commands, ts: 1,
                          data: ["cmds": [["cmd_id": "run", "line": "wait 5000", "mode": "dry-run"]]]))
        #expect(s.busy && s.inFlight?.cmd_id == "run")
        #expect(s.acceptsTakeover)
        let decision = tap.handle(ObservedInput(kind: .mouseDown, time: 1))
        #expect(decision == .interrupt)
        #expect(!s.busy && s.inFlight == nil && s.queue.isEmpty)
        #expect(s.connection.sentEvents == 1)
    }

    @MainActor @Test func pendingConfirmationWhilePlanningAloneIgnoresTypingAndClicks() {
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Working"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        #expect(overlay.model.confirm != nil)
        #expect(!s.acceptsTakeover)
        #expect(tap.handle(ObservedInput(kind: .keyDown, keyCode: 0, time: 1)) == .ignore)
        #expect(tap.handle(ObservedInput(kind: .mouseDown, time: 1.1)) == .ignore)
        #expect(overlay.model.confirm != nil)
        #expect(s.connection.sentEvents == 0)
        #expect(!s.busy && s.executor.held.isEmpty)
    }

    @MainActor @Test func pointerMotionRightAfterApprovingConfirmationDoesNotPause() {
        var cfg = SessionConfig()
        cfg.mode = .drive
        cfg.driveConsent = true
        cfg.captureEnabled = false
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        let approveAt = s.clock.now()
        overlay.model.confirm = nil
        s.confirmAnswered(id: "c1", approved: true)
        #expect(s.connection.sentEvents == 1)

        // Brain immediately replies with Working (dispatch.py) while the user's
        // hand is still leaving the Now button.
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Working"]))
        #expect(s.acceptsTakeover)
        var decisions: [InputArbiter.Decision] = []
        for i in 0..<6 {
            decisions.append(tap.handle(ObservedInput(kind: .mouseMove, time: approveAt + 0.05 + 0.08 * Double(i),
                                                      x: 400 + Double(i) * 15, y: 300)))
        }
        #expect(decisions.contains(.interrupt))
        #expect(s.connection.sentEvents == 1 && s.acceptsTakeover)

        // After the grace window ends, normal pointer motion takes over again.
        let afterGrace = approveAt + ClientSession.confirmPointerGrace + 0.1
        for i in 0..<4 {
            tap.handle(ObservedInput(kind: .mouseMove, time: afterGrace + 0.02 * Double(i),
                                     x: 500 + Double(i) * 10, y: 300))
        }
        #expect(s.connection.sentEvents == 2 && !s.acceptsTakeover)
    }

    @MainActor @Test func pointerMotionCrossingDisplayBoundaryDuringGraceDoesNotPause() {
        var cfg = SessionConfig()
        cfg.mode = .drive
        cfg.driveConsent = true
        cfg.captureEnabled = false
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        let approveAt = s.clock.now()
        overlay.model.confirm = nil
        s.confirmAnswered(id: "c1", approved: true)
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Working"]))
        #expect(s.connection.sentEvents == 1 && s.acceptsTakeover)

        // Moving off Now and across the seam between display 0 (right edge
        // x = 1440) and display 1 during the grace window is still passive.
        let crossing: [(Double, Double)] = [(1435, 300), (1445, 300), (1460, 300), (1480, 300)]
        var decisions: [InputArbiter.Decision] = []
        for (i, p) in crossing.enumerated() {
            decisions.append(tap.handle(ObservedInput(kind: .mouseMove, time: approveAt + 0.05 + 0.08 * Double(i),
                                                      x: p.0, y: p.1)))
        }
        #expect(decisions.contains(.interrupt))
        #expect(s.connection.sentEvents == 1 && s.acceptsTakeover)

        // The same crossing after the grace window ends still takes over.
        let afterGrace = approveAt + ClientSession.confirmPointerGrace + 0.1
        var decision = InputArbiter.Decision.ignore
        for (i, p) in crossing.enumerated() {
            decision = tap.handle(ObservedInput(kind: .mouseMove, time: afterGrace + 0.02 * Double(i),
                                                x: p.0, y: p.1))
            if decision == .interrupt { break }
        }
        #expect(decision == .interrupt)
        #expect(s.connection.sentEvents == 2 && !s.acceptsTakeover)
    }

    @MainActor @Test func explicitInputDuringConfirmGraceStillTakesOver() {
        let cases: [(String, ObservedInput)] = [
            ("click", ObservedInput(kind: .mouseDown, time: 0)),
            ("key", ObservedInput(kind: .keyDown, keyCode: 0, time: 0)),
            ("scroll", ObservedInput(kind: .scroll, time: 0)),
            ("drag", ObservedInput(kind: .mouseDrag, time: 0)),
            ("flags", ObservedInput(kind: .flagsChanged, time: 0, flags: CGEventFlags.maskShift.rawValue)),
            ("esc", ObservedInput(kind: .keyDown, keyCode: 53, time: 0)),
        ]
        for (name, template) in cases {
            var cfg = SessionConfig()
            cfg.mode = .drive
            cfg.driveConsent = true
            cfg.captureEnabled = false
            let overlay = OverlayController()
            let s = ClientSession(config: cfg, overlay: overlay)
            let tap = UserInputTap(clock: s.clock)
            tap.agentBusy = { s.acceptsTakeover }
            tap.onDecision = { d, input in s.userInput(d, input: input) }
            s.tap = tap

            s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
            s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
            let approveAt = s.clock.now()
            overlay.model.confirm = nil
            s.confirmAnswered(id: "c1", approved: true)
            s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Working"]))
            #expect(s.acceptsTakeover)

            var input = template
            input.time = approveAt + 0.2
            let d = tap.handle(input)
            #expect(d == .interrupt, "\(name)")
            #expect(s.connection.sentEvents == 2 && !s.acceptsTakeover, "\(name)")
        }
    }

    @MainActor @Test func heldInputDuringConfirmGraceStillTakesOverAndReleasesIt() {
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        let approveAt = s.clock.now()
        overlay.model.confirm = nil
        s.confirmAnswered(id: "c1", approved: true)
        #expect(s.connection.sentEvents == 1)

        // The approved action holds Shift, then pointer motion interrupts
        // within the grace window. Held input must not be suppressed.
        #expect(s.executor.execute(.hold(key: "shift"), mapping: nil).ok)
        #expect(!s.executor.held.isEmpty)
        #expect(s.acceptsTakeover)
        var decision = InputArbiter.Decision.ignore
        for i in 0..<3 {
            decision = tap.handle(ObservedInput(kind: .mouseMove, time: approveAt + 0.05 + 0.01 * Double(i),
                                                x: 400 + Double(i) * 10, y: 300))
        }
        #expect(decision == .interrupt)
        #expect(s.executor.held.isEmpty)
        #expect(s.connection.sentEvents == 2)
        #expect(!s.acceptsTakeover)
    }

    @MainActor @Test func graceDoesNotLeakAcrossStopResumeAndNewTask() {
        var cfg = SessionConfig()
        cfg.mode = .drive
        cfg.driveConsent = true
        cfg.captureEnabled = false
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        let approveAt = s.clock.now()
        overlay.model.confirm = nil
        s.confirmAnswered(id: "c1", approved: true)
        #expect(s.connection.sentEvents == 1)

        // Stop, resume and start a new task inside the old grace window.
        s.userStop()
        s.resumeInput()
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": "Working"]))
        let sentBeforeMove = s.connection.sentEvents
        #expect(s.acceptsTakeover)
        var decision = InputArbiter.Decision.ignore
        for i in 0..<3 {
            decision = tap.handle(ObservedInput(kind: .mouseMove, time: approveAt + 0.1 + 0.01 * Double(i),
                                                x: 400 + Double(i) * 10, y: 300))
        }
        #expect(decision == .interrupt)
        #expect(s.connection.sentEvents == sentBeforeMove + 1)
        #expect(!s.acceptsTakeover)
    }

    @MainActor @Test func graceDoesNotLeakAcrossNewConfirmationOrDenial() {
        var cfg = SessionConfig()
        cfg.mode = .drive
        cfg.driveConsent = true
        cfg.captureEnabled = false
        let overlay = OverlayController()
        let s = ClientSession(config: cfg, overlay: overlay)
        let tap = UserInputTap(clock: s.clock)
        tap.agentBusy = { s.acceptsTakeover }
        tap.onDecision = { d, input in s.userInput(d, input: input) }
        s.tap = tap

        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
        s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
        let approveAt = s.clock.now()
        overlay.model.confirm = nil
        s.confirmAnswered(id: "c1", approved: true)
        #expect(s.acceptsTakeover)

        // A new confirmation and its denial arrive while the old grace would
        // still run; no stale grace may survive.
        s.confirm(ConfirmRequest(confirmID: "c2", cmdID: "cmd2", summary: "Press Return", countdown: 10))
        overlay.model.confirm = nil
        s.confirmAnswered(id: "c2", approved: false)
        #expect(s.acceptsTakeover)
        let sentBeforeMove = s.connection.sentEvents
        var decision = InputArbiter.Decision.ignore
        for i in 0..<3 {
            decision = tap.handle(ObservedInput(kind: .mouseMove, time: approveAt + 0.1 + 0.01 * Double(i),
                                                x: 400 + Double(i) * 10, y: 300))
        }
        #expect(decision == .interrupt)
        #expect(s.connection.sentEvents == sentBeforeMove + 1)
        #expect(!s.acceptsTakeover)
    }

    @MainActor @Test func explicitInputImmediatelyAfterApprovalHaltsBeforeWorkingWhileGraceIgnoresMouseMotion() {
        let cases: [(String, ObservedInput)] = [
            ("click", ObservedInput(kind: .mouseDown, time: 0)),
            ("key", ObservedInput(kind: .keyDown, keyCode: 0, time: 0)),
        ]
        for (name, template) in cases {
            var cfg = SessionConfig()
            cfg.mode = .drive
            cfg.driveConsent = true
            cfg.captureEnabled = false
            let overlay = OverlayController()
            let s = ClientSession(config: cfg, overlay: overlay)
            let tap = UserInputTap(clock: s.clock)
            tap.agentBusy = { s.acceptsTakeover }
            tap.onDecision = { d, input in s.userInput(d, input: input) }
            s.tap = tap

            s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": "Waiting for you"]))
            s.confirm(ConfirmRequest(confirmID: "c1", cmdID: "cmd1", summary: "Press Return", countdown: 10))
            let approveAt = s.clock.now()
            overlay.model.confirm = nil
            s.confirmAnswered(id: "c1", approved: true)
            #expect(s.connection.sentEvents == 1, "\(name)")
            // No `Working` label has arrived yet, but control is already active.
            #expect(s.acceptsTakeover, "\(name)")

            // Passive pointer motion during grace is still ignored.
            var moveDecision = InputArbiter.Decision.ignore
            for i in 0..<3 {
                moveDecision = tap.handle(ObservedInput(kind: .mouseMove, time: approveAt + 0.05 + 0.01 * Double(i),
                                                        x: 400 + Double(i) * 10, y: 300))
            }
            #expect(moveDecision == .interrupt, "\(name)")
            #expect(s.connection.sentEvents == 1 && s.acceptsTakeover, "\(name)")

            // Explicit input in the same gap halts immediately.
            var input = template
            input.time = approveAt + 0.1
            let decision = tap.handle(input)
            #expect(decision == .interrupt, "\(name)")
            #expect(s.connection.sentEvents == 2 && !s.acceptsTakeover, "\(name)")
        }
    }
}
