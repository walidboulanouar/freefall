import Foundation
import ScreenCaptureKit
import Testing
@testable import FreefallClient
import FreefallCore

/// No screen capture or system permission prompt. Only exercise the failure callback.
@MainActor
@Suite struct CaptureStartTests {
    @Test func reportsOneActionableErrorPerFailureAndAllowsRetry() {
        var config = SessionConfig()
        config.captureMode = .app
        config.targetApp = "PrivateTestTarget"
        let session = ClientSession(config: config)
        let source = ScreenCapturer(options: session.configCapture(), clock: session.clock) { _ in }
        session.capturer = source
        session.capturing = true
        var errors: [ErrorEvent] = []
        var logs: [String] = []
        session.events.error = { errors.append($0) }
        session.events.log = { logs.append($0) }
        let refused = NSError(domain: SCStreamError.errorDomain, code: SCStreamError.Code.userDeclined.rawValue,
                              userInfo: [NSLocalizedDescriptionKey: "PrivateTestTarget"])
        session.captureStartFailed(source, error: refused, permitted: false)
        session.captureStartFailed(source, error: refused, permitted: false)
        #expect(!session.capturing)
        #expect(errors.count == 1 && errors.first?.code == "capture_permission")
        #expect(errors.first?.message.contains("Screen Recording") == true)
        #expect(errors.first?.message.contains("quit and reopen") == true)
        session.captureStartFailed(source, error: NSError(domain: "Freefall", code: 2), permitted: true)
        #expect(errors.last?.message == "Show the shared app's window")
        #expect(!logs.joined().contains("PrivateTestTarget"))
        #expect(session.configCapture().mode == .app)
        #expect(session.configCapture().targetApp == config.targetApp)
    }

    @Test func explicitDenialOverridesAPositivePreflightAndStopsRestarting() {
        let session = ClientSession(config: SessionConfig())
        let source = session.newCapturer()
        session.capturer = source
        session.captureStopped(source)
        #expect(session.captureRestart != nil)
        var codes: [String] = []
        session.events.error = { codes.append($0.code) }

        let denied = NSError(domain: SCStreamError.errorDomain, code: SCStreamError.Code.userDeclined.rawValue)
        session.captureStartFailed(source, error: denied, permitted: true)

        #expect(session.captureRestart == nil)
        #expect(codes == ["capture_permission"])
        session.close()
    }

    @Test func distinguishesMissingSelectionFromOtherCaptureFailures() {
        var config = SessionConfig()
        config.captureMode = .app
        let session = ClientSession(config: config)
        let source = ScreenCapturer(options: session.configCapture(), clock: session.clock) { _ in }
        session.capturer = source
        var errors: [String] = []
        session.events.error = { errors.append($0.message) }
        session.captureStartFailed(source, error: NSError(domain: "Freefall", code: 2), permitted: true)
        session.captureStartFailed(source, error: NSError(domain: "Different", code: SCStreamError.Code.userDeclined.rawValue),
                                   permitted: false)
        #expect(errors == ["Choose an app to share", "Screen capture failed. Try reconnecting."])
        #expect(session.configCapture().mode == .app && session.configCapture().targetApp == nil)
    }

    @Test func ignoresLateFailureAfterReplacementOrClose() {
        let session = ClientSession(config: SessionConfig())
        let old = ScreenCapturer(options: CaptureOptions(), clock: session.clock) { _ in }
        let current = ScreenCapturer(options: CaptureOptions(), clock: session.clock) { _ in }
        session.capturer = current
        session.capturing = true
        var errors: [ErrorEvent] = []
        session.events.error = { errors.append($0) }
        let failure = NSError(domain: "Test", code: 1)
        session.captureStartFailed(old, error: failure, permitted: false)
        #expect(session.capturing && errors.isEmpty)
        session.close()
        session.captureStartFailed(current, error: failure, permitted: true)
        #expect(session.capturing && errors.isEmpty)
    }
}
