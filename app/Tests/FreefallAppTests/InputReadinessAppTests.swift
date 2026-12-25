import Foundation
import FreefallClient
import FreefallCore
import Testing
@testable import FreefallApp

/// A request made while Freefall.app lacks a grant is not queued or sent: the
/// answer card names the missing grant, and the status for `freefall-client doctor` is
/// recorded either way.
private final class CountingMic: MicrophoneStreaming {
    var onChunk: ((Data) -> Void)?
    var onLevel: ((Double) -> Void)?
    var deviceID: UInt32?
    private(set) var starts = 0
    func start() throws { starts += 1 }
    func stop() {}
}

@MainActor
private func readinessState(_ p: InputReadiness.Permissions, mic: CountingMic = CountingMic())
    -> (AppState, () -> [InputReadiness.Status]) {
    KeychainStore.service = "ai.freefall.input-readiness-tests"
    // Each test gets its own defaults: Swift Testing interleaves main-actor
    // tests while an async test sleeps, and a shared suite lets another test
    // clear settings such as handsFreeProviderAudio underneath it.
    let suite = "ai.freefall.app.input-readiness-tests.\(UUID().uuidString)"
    let store = UserDefaults(suiteName: suite)!
    store.removePersistentDomain(forName: suite)
    // A real in-progress task in persisted history makes the test mic busy.
    let history = HistoryStore.enabled
    HistoryStore.enabled = false
    let s = AppState(store: store, mic: mic)
    HistoryStore.enabled = history
    s.keyIsSaved = { _ in false }
    s.provider = "OpenAI"
    s.model = "gpt-6-luna"
    s.captureMode = .screen
    s.consent = Disclosure.Consent(accepted: Set(s.recipients(includeLive: true)))
    s.startAudioWatch = { _ in { } }
    s.readPermissions = { p }
    var recorded: [InputReadiness.Status] = []
    s.recordReadiness = { recorded.append($0) }
    s.session = ClientSession(config: SessionConfig())
    s.status = .connected
    return (s, { recorded })
}

@MainActor @Test func typedRequestWithoutScreenRecordingIsNotSentAndSaysWhatToTurnOn() {
    let (s, recorded) = readinessState(.init(screenRecording: false, accessibility: true, microphone: .allowed))
    s.draft = "open the Downloads folder"
    s.ask("open the Downloads folder")
    #expect(s.pendingText.isEmpty)
    #expect(s.answerIsProblem)
    #expect(s.answer?.contains("Screen Recording is off for Freefall") == true)
    #expect(s.draft == "open the Downloads folder", "the request can be sent again once it is fixed")
    let status = recorded().last
    #expect(status?.problems == ["screen-recording", "model-key"])
    #expect(status?.provider == "OpenAI")
}

/// The preflight said no, but this session's capture delivered a frame a
/// moment ago: Screen Recording works, so the request goes out.
@MainActor @Test func aPreflightFalseNegativeDoesNotStopARequestWhileFramesArrive() {
    let (s, recorded) = readinessState(.init(screenRecording: false, accessibility: true, microphone: .allowed))
    s.session?.noteScreenFrame()
    s.draft = "scroll down"
    s.ask("scroll down")
    #expect(!s.answerIsProblem)
    #expect(s.answer == nil)
    #expect(s.draft.isEmpty, "sent at once")
    let status = recorded().last
    #expect(status?.screenRecording == false)
    #expect(status?.screenFramesSeen == true)
    #expect(status?.problems == ["model-key"])
}

@MainActor @Test func anOldFrameIsNoProofOfScreenRecording() {
    let (s, _) = readinessState(.init(screenRecording: false, accessibility: true, microphone: .allowed))
    s.session?.noteScreenFrame(at: Date().addingTimeInterval(-60))
    s.ask("scroll down")
    #expect(s.pendingText.isEmpty)
    #expect(s.answer?.contains("Screen Recording is off for Freefall") == true)
}

@MainActor @Test func typedRequestWithoutAccessibilityIsNotSent() {
    let (s, _) = readinessState(.init(screenRecording: true, accessibility: false, microphone: .denied))
    s.ask("scroll down")
    #expect(s.pendingText.isEmpty)
    #expect(s.answer?.contains("is off for Freefall, so no screen is sent") == true)
}

@MainActor @Test func talkShortcutWithTheMicrophoneOffDoesNotShowListening() {
    let mic = CountingMic()
    let (s, recorded) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .denied), mic: mic)
    s.startListening()
    #expect(mic.starts == 0)
    #expect(!s.listening)
    #expect(s.answer?.contains("the microphone is off for Freefall") == true)
    #expect(recorded().last?.microphone == .denied)
}

@MainActor @Test func typingStillWorksWithTheMicrophoneOff() {
    let (s, _) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .denied))
    s.draft = "scroll down"
    s.ask("scroll down")  // the session is up: sent at once
    #expect(s.draft.isEmpty)
    #expect(!s.answerIsProblem)
    #expect(s.answer == nil)
}

@MainActor @Test func selfTestSessionsAreNeverStopped() {
    let (s, recorded) = readinessState(.init(screenRecording: false, accessibility: false, microphone: .denied))
    s.quietSessions = true
    #expect(s.checkReadiness(for: .typed) == nil)
    #expect(recorded().count == 1)
}

@MainActor @Test func capturedPixelsClearOnlyTheStaleScreenWarning() throws {
    let (s, records) = readinessState(.init(screenRecording: false, accessibility: false, microphone: .allowed))
    let session = try #require(s.session)
    s.wire(session)
    s.ask("scroll down")
    #expect(s.answer?.contains(Bundle.main.bundlePath) == true)
    session.noteScreenFrame()
    #expect(!s.answerIsProblem)
    #expect(records().last?.screenFramesSeen == true)
    #expect(s.checkReadiness(for: .typed)?.id == "accessibility")
    s.showProblem("A separate error")
    session.noteScreenFrame()
    #expect(s.answer == "A separate error")
}

@MainActor @Test func handsFreeUsesTheTalkWireForEveryTurn() throws {
    let (state, _) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .allowed))
    let session = try #require(state.session)
    state.defaults.set(true, forKey: "handsFreeProviderAudio")
    let voice = HandsFree(state, showPanel: false)
    state.handsFree = voice
    let chunks = [Data(repeating: 12, count: 1920), Data(repeating: 20, count: 1920)]
    voice.submit(chunks)
    #expect(session.connection.sentEvents == 0)
    voice.beginConversation()
    voice.submit([])
    #expect(session.connection.sentFrames == 0)
    for (i, title) in ["Open Google Chrome", "Open a new tab", "Click the Chrome menu button"].enumerated() {
        voice.submit(chunks)
        voice.submit(chunks)
        #expect(session.connection.sentFrames == 2 * (i + 1))
        #expect(session.connection.sentEvents == i + 1)
        voice.update(TaskUpdated(taskID: String(i), state: "active", title: title))
        voice.update(TaskUpdated(taskID: String(i), state: "done", title: title))
    }
    #expect(state.audioSeq == 6)
    #expect(state.pendingText.isEmpty)
    voice.end()
    voice.submit(chunks)
    #expect(session.connection.sentEvents == 3)
}

@MainActor @Test func handsFreeSurfacesSpeechFailureAndHonorsStop() {
    let (state, _) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .allowed))
    state.defaults.set(true, forKey: "handsFreeProviderAudio")
    let voice = HandsFree(state, showPanel: false)
    voice.beginConversation()
    voice.finishClip(control: "Stop listening.")
    voice.submit([Data(count: 1920)])
    #expect(state.session?.connection.sentEvents == 0)
    voice.beginConversation()
    voice.submit([Data(repeating: 8, count: 1920)])
    voice.taskError("Speech model unavailable")
    #expect(state.answerIsProblem && state.answer == "Speech model unavailable")
}

@MainActor @Test func voiceQuestionSurvivesCaptureRestartAndDismissesOnCancel() {
    let (state, _) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .allowed))
    state.defaults.set(true, forKey: "handsFreeProviderAudio")
    let voice = HandsFree(state, showPanel: false)
    voice.beginConversation()
    voice.submit([Data(repeating: 8, count: 1920)])
    var task = TaskUpdated(taskID: "1", state: "active", title: "Write that I have an appointment", origin: "user")
    task.dictation = true
    voice.update(task)
    #expect(voice.unclearFocus("type (the focused element is unknown)"))
    voice.taskError("declined")
    voice.reply()
    #expect(voice.question?.contains("retry") == true)
    voice.end()
    #expect(voice.question == nil)
}

@MainActor @Test func mixedTurnsKeepTheQuestionUntilTheAnswerStarts() async throws {
    let (state, _) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .allowed))
    let session = try #require(state.session)
    state.defaults.set(true, forKey: "handsFreeProviderAudio")
    let voice = HandsFree(state, showPanel: false)
    state.handsFree = voice
    state.ask("Which folder?")
    voice.update(TaskUpdated(taskID: "a", state: "active", title: "Which folder?"))
    voice.reply("Which one?")
    var task = TaskUpdated(taskID: "a", state: "done", title: "Which folder?")
    task.needs_input = true
    voice.update(task)
    #expect(!state.conversationActive)
    voice.beginConversation()
    try await Task.sleep(nanoseconds: 5_000_000_000)
    #expect(voice.question == "Which one?")
    state.ask("The first")
    #expect(voice.question == "Which one?")
    #expect(session.connection.sentEvents == 2)
    voice.update(TaskUpdated(taskID: "b", state: "active", title: "The first"))
    #expect(voice.question == nil)
    voice.update(TaskUpdated(taskID: "b", state: "done", title: "The first"))
    voice.submit([Data(count: 1920)])
    #expect(session.connection.sentFrames == 1)
    state.stop()
    #expect(!state.conversationActive)
    voice.submit([Data(count: 1920)])
    #expect(session.connection.sentFrames == 1)
}

@Test func endpointKeepsTheEndOfLongerRequests() {
    var clip = VoiceClip()
    for _ in 0..<8 { clip.append(Data(repeating: 12, count: 1920)) }
    for _ in 0..<11 { clip.append(Data(count: 1920)) }
    #expect(clip.ready("Open a new tab."))
    #expect(clip.ready("Launch Calendar"))
    #expect(clip.ready("Click the blue button"))
    #expect(!clip.ready("Open my"))
    #expect(!clip.ready("Open a new tab in"))
    #expect(!clip.ready("Write that I have an appointment tomorrow"))
    #expect(!clip.ready("Open a new tab and"))
    #expect(!clip.ready(""))
    clip.append(Data(repeating: 12, count: 1920))
    #expect(!clip.ready("Open a new tab"))
}

@MainActor @Test func pushToTalkCarriesDesktopContextWithoutOpeningTheMic() throws {
    let (state, _) = readinessState(.init(screenRecording: true, accessibility: true, microphone: .allowed))
    let session = try #require(state.session)
    let voice = HandsFree(state, showPanel: false)
    state.handsFree = voice
    let offers = URL(fileURLWithPath: "/tmp/Offers")
    var opened = ExecOutcome(ok: true, via: "workspace")
    opened.openedFolder = offers
    _ = voice.pushEnded()
    voice.commandFinished(opened)
    voice.update(TaskUpdated(taskID: "1", state: "done", title: "Open my Offers folder"))
    _ = voice.pushEnded()
    #expect(session.voiceFolders?.previous == offers)
    #expect(!state.conversationActive && !state.listening)
    opened.openedFolder = nil
    opened.openedChrome = true
    voice.commandFinished(opened)
    voice.update(TaskUpdated(taskID: "2", state: "done", title: "Open Google Chrome"))
    _ = voice.pushEnded()
    #expect(session.chromeFollowUp && session.voiceFolders?.previous == nil)
    state.stop()
    #expect(!session.chromeFollowUp && session.voiceFolders == nil)
}
