import AppKit
import Foundation
import Testing
@testable import FreefallApp
@testable import FreefallClient
@testable import FreefallCore

private final class CountedMic: MicrophoneStreaming {
    var onChunk: ((Data) -> Void)?
    var onLevel: ((Double) -> Void)?
    var deviceID: UInt32?
    var open = false
    func start() throws { open = true }
    func stop() { open = false }
}

@MainActor @Suite(.serialized) struct DisclosureWaitTests {
    /// A Local user with an open session; nothing real starts.
    fileprivate func localUser() -> (AppState, CountedMic, () -> Int, () -> [String]) {
        let suite = "ai.freefall.app.disclosure-wait-tests"
        let store = UserDefaults(suiteName: suite)!
        store.removePersistentDomain(forName: suite)
        let mic = CountedMic()
        let s = AppState(store: store, mic: mic)
        s.onboarded = true
        s.keyIsSaved = { _ in false }
        s.chatgptSignIn = .chatgpt
        s.agentAccounts = [.codex: .signedIn, .claude: .missing, .antigravity: .missing]
        s.speechModel = ""
        s.provider = "Local"
        s.model = "qwen3-vl:4b-instruct"
        s.consent = Disclosure.Consent(accepted: Set(s.recipients(includeLive: false)))
        s.startAudioWatch = { _ in {} }
        s.readPermissions = { .init(screenRecording: true, accessibility: true, microphone: .allowed) }
        s.recordReadiness = { _ in }
        s.autoStartBrain = true
        var asks = 0, specs: [String] = [], running = true
        s.brainIsRunning = { running }
        s.stopOwnBrain = { done in running = false; done() }
        s.showDisclosure = { asks += 1 }
        s.ensureBrain = { [unowned s] _, _ in specs.append(s.brainProviderSpec) }
        s.session = ClientSession(config: SessionConfig())
        s.status = .connected
        return (s, mic, { asks }, { specs })
    }

    func closeDisclosureWindow(_ s: AppState) {
        _ = NSApplication.shared
        let w = AppWindows.make("disclosure", state: s)  // never put on screen
        w.isReleasedWhenClosed = false
        w.close()
    }

    /// Live was clicked and its company not accepted: Talk goes on as before.
    @Test func closingTheDisclosureForgetsLive() {
        let (s, mic, asks, _) = localUser()
        s.setLive(true)
        #expect(s.wantsLive && !s.disclosureAccepted && asks() == 1)
        closeDisclosureWindow(s)
        #expect(!s.wantsLive && !s.needsDisclosure && s.disclosureAccepted && s.session != nil)
        s.startListening()
        #expect(s.listening && mic.open && asks() == 1)
        s.stopListening()
    }

    /// The connection dropped while the window was open: closing it reconnects.
    @Test func closingTheDisclosureReconnects() {
        let (s, _, _, specs) = localUser()
        s.setLive(true)
        s.connect()
        #expect(s.session == nil && specs().isEmpty)
        closeDisclosureWindow(s)
        #expect(specs().count == 1 && specs()[0].hasPrefix("ollama:"))
    }

    /// Another company still waits: its question stays, and accepting it does
    /// not turn on Live.
    @Test func closingTheDisclosureKeepsTheOtherQuestion() {
        let (s, mic, _, specs) = localUser()
        s.provider = "Anthropic"
        s.model = ModelChoice.preselectedModel(provider: "Anthropic")
        s.brainSettingsChanged()
        s.setLive(true)
        closeDisclosureWindow(s)
        #expect(!s.wantsLive && s.needsDisclosure && s.offersRetry && specs().isEmpty)
        s.acceptDisclosure()
        #expect(!s.live && !mic.open && specs().count == 1)
    }
}
