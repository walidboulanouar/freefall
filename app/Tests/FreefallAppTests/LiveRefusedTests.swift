import Foundation
import FreefallClient
import FreefallCore
import Testing
@testable import FreefallApp

private final class FakeMic: MicrophoneStreaming {
    var onChunk: ((Data) -> Void)?
    var onLevel: ((Double) -> Void)?
    var deviceID: UInt32?
    func start() throws {}
    func stop() {}
}

/// Live stays available while the voice stays on this Mac: it uses the
/// on-device Live backend, so the microphone never leaves this computer.
@MainActor
@Suite struct LiveRefusedTests {
    func liveState(model: String = "", voiceLocal: Bool = false) -> AppState {
        KeychainStore.service = "ai.freefall.live-local-tests"
        let suite = "ai.freefall.app.live-local-tests"
        let store = UserDefaults(suiteName: suite)!
        store.removePersistentDomain(forName: suite)
        let s = AppState(store: store, mic: FakeMic())
        s.keyIsSaved = { _ in false }
        s.chatgptSignIn = .chatgpt
        s.agentAccounts = [.codex: .signedIn, .claude: .missing, .antigravity: .missing]
        s.speechModel = model
        s.voiceLocal = voiceLocal
        s.provider = "OpenAI"
        s.model = "gpt-6-luna"
        s.captureMode = .screen
        s.consent = Disclosure.Consent(accepted: Set(s.recipients(includeLive: true)))
        s.startAudioWatch = { _ in { } }
        s.readPermissions = { .init(screenRecording: true, accessibility: true, microphone: .allowed) }
        s.recordReadiness = { _ in }
        s.session = ClientSession(config: SessionConfig())
        s.status = .connected
        return s
    }

    @Test func localSpeechStartsLiveOnThisMac() {
        let state = liveState(model: "whisper:small")
        state.setLive(true)
        #expect(state.live)
        #expect(state.liveSpec == LiveProviders.localDefault)
    }

    @Test func theSwitchAlsoStartsLocalLive() {
        let state = liveState(voiceLocal: true)
        state.setLive(true)
        #expect(state.live)
        #expect(LiveProviders.isLocal(state.liveSpec))
    }

    @Test func onboardingSaysASpeechModelKeepsLiveOnThisMac() {
        let state = onboardingState()
        #expect(!OnboardingView(state: state, flow: .walked(to: .voice)).speechNote.contains("Live"))
        state.speechModel = "whisper:small"
        let note = OnboardingView(state: state, flow: .walked(to: .voice)).speechNote
        #expect(note.contains("on-device Live"))
        #expect(!note.contains("Live mode stays off"))
    }
}
