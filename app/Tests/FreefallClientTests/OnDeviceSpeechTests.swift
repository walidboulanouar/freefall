import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

/// Push to talk always has a path that works: when the brain's speech paths
/// fail, Apple's on-device speech transcribes the app's own copy. A fake
/// recognizer stands in for Apple's; no microphone, no window, no network.
final class FakeRecognizer: OnDeviceRecognizer {
    var onDevice: Bool
    var allowed: Bool
    var result: Result<String, Error>
    var heard: [Data] = []

    init(onDevice: Bool = true, allowed: Bool = true, result: Result<String, Error> = .success("open safari")) {
        self.onDevice = onDevice
        self.allowed = allowed
        self.result = result
    }

    func supportsOnDevice(_ locale: Locale) -> Bool { onDevice }
    func authorize() async -> Bool { allowed }
    func transcribe(_ pcm: Data, locale: Locale) async throws -> String {
        heard.append(pcm)
        return try result.get()
    }
}

@MainActor @Suite struct OnDeviceSpeechTests {
    @Test func theOrderIsConfiguredThenDownloadedThenAppleThenSetUp() {
        #expect(SpeechFallback.order == [.configured, .downloadedLocal, .appleOnDevice, .setUp])
    }

    @Test func appleIsChosenOnlyWhenTheBrainAskedAndItRunsOnDevice() async {
        let en = Locale(identifier: "en-US")
        #expect(await SpeechFallback.choose(brainAsked: true, recognizer: FakeRecognizer(), locale: en, hasAudio: true)
            == .appleOnDevice)
        #expect(await SpeechFallback.choose(brainAsked: false, recognizer: FakeRecognizer(), locale: en, hasAudio: true)
            == .setUp)
        #expect(await SpeechFallback.choose(brainAsked: true, recognizer: nil, locale: en, hasAudio: true) == .setUp)
        #expect(await SpeechFallback.choose(brainAsked: true, recognizer: FakeRecognizer(), locale: en, hasAudio: false)
            == .setUp)
        #expect(await SpeechFallback.choose(brainAsked: true, recognizer: FakeRecognizer(allowed: false), locale: en,
                                            hasAudio: true) == .setUp)
    }

    @Test func aLanguageWithoutOnDeviceRecognitionNeverGoesToAServer() async {
        let r = FakeRecognizer(onDevice: false)
        #expect(await SpeechFallback.choose(brainAsked: true, recognizer: r, locale: Locale(identifier: "xx"),
                                            hasAudio: true) == .setUp)
        #expect(r.heard.isEmpty)
    }

    @Test func theRealRequestIsAlwaysOnDevice() {
        let request = AppleOnDeviceSpeech.request()
        #expect(request.requiresOnDeviceRecognition)
        #expect(!request.shouldReportPartialResults)
    }

    @Test func pushToTalkPCMBecomesA24kMonoBuffer() throws {
        let pcm = PCMChunker.littleEndian([1, -2, 300])
        let b = try #require(AppleOnDeviceSpeech.buffer(pcm))
        #expect(b.format.sampleRate == 24_000 && b.format.channelCount == 1)
        #expect(b.frameLength == 3)
        let s = try #require(b.int16ChannelData?[0])
        #expect([s[0], s[1], s[2]] == [1, -2, 300])
        #expect(AppleOnDeviceSpeech.buffer(Data()) == nil)
    }

    @Test func theLocaleIsTheVoiceLanguageElseTheMacs() {
        #expect(SpeechFallback.locale(voiceLanguage: "fr").identifier == "fr")
        #expect(SpeechFallback.locale(voiceLanguage: "") == Locale.current)
    }

    // MARK: - Through the session

    func session(_ r: FakeRecognizer?) -> (ClientSession, () -> [Envelope], () -> [ErrorEvent]) {
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        cfg.inputTap = false
        cfg.captureEnabled = false
        cfg.onDeviceSpeech = r
        let s = ClientSession(config: cfg, overlay: OverlayController())
        var sent: [Envelope] = []
        var errors: [ErrorEvent] = []
        s.connection.sentTap = { sent.append($0) }
        s.events.error = { errors.append($0) }
        return (s, { sent }, { errors })
    }

    func audioError(_ s: ClientSession, fallback: Bool?) {
        var data: JSONValue = ["code": .string("audio"), "message": .string("No key for OpenAI speech. See Settings.")]
        if let fallback { data = ["code": .string("audio"), "message": data["message"]!, "speech_fallback": .bool(fallback)] }
        s.handle(Envelope(type: EventType.error, ts: 0, data: data))
    }

    func talk(_ s: ClientSession) {
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([100, -100, 200]), seq: 1)
        s.sendAudio(PCMChunker.littleEndian([50]), seq: 2)
        s.endAudio()
    }

    func waitFor(_ done: () -> Bool) async throws {
        for _ in 0..<200 where !done() { try await Task.sleep(nanoseconds: 5_000_000) }
    }

    @Test func aRecordingTheBrainCouldNotTranscribeIsSentAsTextFromAppleOnDevice() async throws {
        let r = FakeRecognizer()
        let (s, sent, errors) = session(r)
        talk(s)
        audioError(s, fallback: true)
        try await waitFor { sent().contains { $0.type == EventType.inputTextAppend } }
        let text = try #require(sent().last { $0.type == EventType.inputTextAppend })
        #expect(text.data["text"]?.string == "open safari")
        #expect(text.data["spoken"]?.bool == true)  // handled as speech: a stop word stops
        #expect(r.heard == [PCMChunker.littleEndian([100, -100, 200, 50])])  // the whole recording, once
        #expect(errors().isEmpty)
        #expect(s.talkPCM.isEmpty)  // not kept after use
    }

    @Test func fallbackDoesNotUseTheRejectedRecording() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8]), seq: 3)  // B
        s.endAudio()
        s.handle(Envelope(type: EventType.error, ts: 0, data: [
            "code": .string("audio_busy"), "message": .string("Still transcribing, try again"),
        ]))
        audioError(s, fallback: true)  // A
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([100, -100, 200, 50])])
    }

    @Test func aFallbackWhileTheNextTalkIsStillHeldGetsItsOwnRecording() async throws {
        let r = FakeRecognizer()
        let (s, _, errors) = session(r)
        talk(s)  // A
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8]), seq: 3)  // B, key still held
        audioError(s, fallback: true)  // A fails before B is released
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([100, -100, 200, 50])])
        s.sendAudio(PCMChunker.littleEndian([9]), seq: 4)
        s.endAudio()
        audioError(s, fallback: true)  // B
        try await waitFor { r.heard.count == 2 }
        #expect(r.heard == [PCMChunker.littleEndian([100, -100, 200, 50]), PCMChunker.littleEndian([7, 8, 9])])
        #expect(errors().isEmpty)
    }

    @Test func aTaskEndingWhileTheNextTranscriptionIsPendingLosesNoFallback() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A transcribes and starts a task
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0, data: ["task_id": .number(1), "state": .string("active"),
                                                                    "title": .string("open safari")]))
        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": .string("Thinking")]))
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8]), seq: 3)  // B, released while A runs
        s.endAudio()
        // A finishes before B's transcription is answered.
        s.handle(Envelope(type: EventType.taskUpdated, ts: 1, data: ["task_id": .number(1), "state": .string("done"),
                                                                   "title": .string("open safari")]))
        s.handle(Envelope(type: EventType.labelUpdated, ts: 2, data: ["label": .string("Listening")]))
        audioError(s, fallback: true)  // B
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8])])
    }

    @Test func aRecordingTheBrainAnsweredIsNotOfferedToALaterFallback() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A
        audioError(s, fallback: nil)  // A was answered (no speech heard, no fallback offered)
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8]), seq: 3)  // B
        s.endAudio()
        audioError(s, fallback: true)  // B
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8])])
    }

    @Test func aStopDropsTheRecordingWhoseTranscriptionWasPending() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A, transcription still pending on the server
        s.userStop()
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": .string("Paused")]))
        s.resumeInput()
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8, 9]), seq: 3)  // C
        s.endAudio()
        audioError(s, fallback: true)  // C
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8, 9])])
    }

    @Test func aLatePausedAfterANewTalkBeganKeepsTheNewRecording() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A, transcription still pending on the server
        s.userStop()
        s.resumeInput()
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8]), seq: 3)  // C begins before the Paused acknowledgement
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": .string("Paused")]))
        s.sendAudio(PCMChunker.littleEndian([9]), seq: 4)
        s.endAudio()
        audioError(s, fallback: true)  // C
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8, 9])])
    }

    @Test func aLatePausedAfterTheNewTalkEndedKeepsTheNewRecording() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A, transcription still pending on the server
        s.userInput(.killAll)  // Esc twice
        s.resumeInput()
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8, 9]), seq: 3)  // C, released before Paused arrives
        s.endAudio()
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": .string("Paused")]))
        audioError(s, fallback: true)  // C
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8, 9])])
    }

    @Test func anActiveTaskRetiresAStopAcknowledgementThatNeverCame() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        talk(s)  // A
        s.userStop()
        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": .string("Paused")]))
        // A second Stop while the brain is still Paused: no Paused label comes.
        s.resumeInput()
        talk(s)
        s.userStop()
        s.resumeInput()
        // An ordinary task runs and ends.
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": .string("Thinking")]))
        s.handle(Envelope(type: EventType.labelUpdated, ts: 2, data: ["label": .string("Listening")]))
        // B is transcribed as the spoken word "stop": the brain sends a fresh Paused.
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([4, 4]), seq: 5)
        s.endAudio()
        s.handle(Envelope(type: EventType.labelUpdated, ts: 3, data: ["label": .string("Paused")]))
        // C asks for the fallback: it is C that must be transcribed, not B.
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian([7, 8, 9]), seq: 6)
        s.endAudio()
        audioError(s, fallback: true)
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8, 9])])
    }

    // MARK: - Recording ids (the brain echoes them on task.updated and audio errors)

    /// Records one push to talk and returns the id its input.audio.end carried.
    func recordTalk(_ s: ClientSession, sent: () -> [Envelope], _ samples: [Int16]) -> String {
        let before = sent().count
        s.beginTalk()
        s.sendAudio(PCMChunker.littleEndian(samples), seq: 1)
        s.endAudio()
        let env = sent()[before...].last { $0.type == EventType.inputAudioEnd }
        return env?.data["recording_id"]?.string ?? ""
    }

    /// The brain announced it echoes recording ids (session.created.recording_ids).
    func announceRecordingIDs(_ s: ClientSession) {
        s.handle(Envelope(type: EventType.sessionCreated, ts: 0, data: ["session": .string("s_1"), "brain": .string("freefall/0.2"),
                                                                        "recording_ids": .bool(true)]))
    }

    func taskActive(_ s: ClientSession, id: String? = nil, task: Int = 1) {
        var data: JSONValue = ["task_id": .number(Double(task)), "state": .string("active"), "title": .string("open safari")]
        if let id { data = ["task_id": .number(Double(task)), "state": .string("active"), "title": .string("open safari"),
                            "recording_id": .string(id)] }
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0, data: data))
    }

    func audioErrorFor(_ s: ClientSession, _ id: String, code: String = "audio", fallback: Bool? = nil) {
        var data: JSONValue = ["code": .string(code), "message": .string("Still transcribing, try again"),
                               "recording_id": .string(id)]
        if let fallback { data = ["code": .string("audio"), "message": .string("No key for OpenAI speech. See Settings."),
                                  "speech_fallback": .bool(fallback), "recording_id": .string(id)] }
        s.handle(Envelope(type: EventType.error, ts: 0, data: data))
    }

    @Test func aQueuedTalkSettledByItsOwnActiveTaskLeavesTheNextRecordingToItsOwnError() async throws {
        let r = FakeRecognizer()
        let (s, sent, _) = session(r)
        announceRecordingIDs(s)
        let idA = recordTalk(s, sent: sent, [100, -100, 200, 50])  // A starts task 1
        taskActive(s, id: idA)
        let idB = recordTalk(s, sent: sent, [7, 8, 9])  // B is transcribed while task 1 runs: queued, not active
        s.handle(Envelope(type: EventType.taskUpdated, ts: 1, data: ["task_id": .number(2), "state": .string("queued"),
                                                                   "title": .string("close the window")]))
        let idC = recordTalk(s, sent: sent, [11, 12, 13])  // C's transcription fails
        audioErrorFor(s, idC, fallback: true)
        try await waitFor { !r.heard.isEmpty }
        #expect(idA != idB && idB != idC)
        #expect(r.heard == [PCMChunker.littleEndian([11, 12, 13])])  // C, not the queued B
        // B is still waiting for its own transcription to start a task.
        #expect(s.talk.pending == [idB])
        // B's own active task later settles B, and nothing else is left.
        taskActive(s, id: idB, task: 2)
        #expect(s.talk.pending.isEmpty)
        // C was already taken for its error: another error for it changes nothing.
        audioErrorFor(s, idC, fallback: true)
        try await Task.sleep(nanoseconds: 50_000_000)
        #expect(r.heard.count == 1)
    }

    @Test func anotherTasksActiveUpdateDoesNotDropAPendingRecording() async throws {
        let r = FakeRecognizer()
        let (s, sent, _) = session(r)
        announceRecordingIDs(s)
        let idA = recordTalk(s, sent: sent, [100, -100, 200, 50])  // A's transcription is still pending
        // A typed request becomes active meanwhile: no recording id.
        taskActive(s)
        audioErrorFor(s, idA, fallback: true)
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([100, -100, 200, 50])])
    }

    @Test func anOverflowErrorForAnotherRecordingLeavesThePendingOne() async throws {
        let r = FakeRecognizer()
        let (s, sent, _) = session(r)
        announceRecordingIDs(s)
        let idA = recordTalk(s, sent: sent, [100, -100, 200, 50])  // A pending
        let idB = recordTalk(s, sent: sent, [1, 2, 3])  // B runs past the cap: its error is about B
        s.handle(Envelope(type: EventType.error, ts: 0, data: ["code": .string("audio"),
                                                               "message": .string("Over 120 s. Say it in parts."),
                                                               "recording_id": .string(idB)]))
        audioErrorFor(s, idA, fallback: true)  // then A's transcription fails
        try await waitFor { !r.heard.isEmpty }
        #expect(idA != idB)
        #expect(r.heard == [PCMChunker.littleEndian([100, -100, 200, 50])])
    }

    @Test func aStopFromTheFrameGuardDropsWhatWaited() async throws {
        let r = FakeRecognizer()
        let (s, sent, _) = session(r)
        announceRecordingIDs(s)
        _ = recordTalk(s, sent: sent, [100, -100, 200, 50])  // A pending; the guard trips and the brain sends Paused
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": .string("Paused")]))
        let idC = recordTalk(s, sent: sent, [11, 12, 13])
        audioErrorFor(s, idC, fallback: true)
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([11, 12, 13])])
    }

    @Test func aLateAudioErrorForAnOldRecordingIsIgnored() async throws {
        let r = FakeRecognizer()
        let (s, sent, _) = session(r)
        announceRecordingIDs(s)
        let idA = recordTalk(s, sent: sent, [100, -100, 200, 50])
        taskActive(s, id: idA)  // A transcribed, settled
        let idB = recordTalk(s, sent: sent, [7, 8, 9])
        audioErrorFor(s, idA, fallback: true)  // a stale error about A: must not take B
        #expect(r.heard.isEmpty)
        audioErrorFor(s, idB, fallback: true)  // B's own error takes B
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [PCMChunker.littleEndian([7, 8, 9])])
    }

    @Test func whenAppleCannotHearItTheBrainsMessageShows() async throws {
        let (s, sent, errors) = session(FakeRecognizer(result: .failure(OnDeviceSpeechError.nothingHeard)))
        talk(s)
        audioError(s, fallback: true)
        try await waitFor { !errors().isEmpty }
        #expect(errors().map(\.message) == ["No key for OpenAI speech. See Settings."])
        #expect(!sent().contains { $0.type == EventType.inputTextAppend })
    }

    @Test func aHeldTalkWithTheSamplesOfTheAnsweredOneKeepsAllItsAudio() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        let a = PCMChunker.littleEndian([100, -100, 200, 50])
        talk(s)  // A: the samples below
        // B starts with the same samples as A while its key is still held.
        s.beginTalk()
        s.sendAudio(a, seq: 3)
        audioError(s, fallback: true)  // A fails while B is still held
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [a])
        // B keeps its own live samples after A's fallback took A.
        s.endAudio()
        audioError(s, fallback: true)  // B
        try await waitFor { r.heard.count == 2 }
        #expect(r.heard == [a, a])
    }

    @Test func aHeldTalkWithTheSamplesOfASettledOneKeepsAllItsAudio() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        let a = PCMChunker.littleEndian([100, -100, 200, 50])
        talk(s)  // A
        // B starts with the same samples as A and is still held when A's transcription succeeds.
        s.beginTalk()
        s.sendAudio(a, seq: 3)
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0, data: ["task_id": .number(1), "state": .string("active"),
                                                                      "title": .string("open safari")]))
        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": .string("Thinking")]))
        s.endAudio()  // B is released after A's events
        audioError(s, fallback: true)  // B's transcription asks for the fallback
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [a])
    }

    @Test func aQueuedTalkIsSettledOnlyOnceByTheActiveTaskAndTheThinkingLabel() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        let b = PCMChunker.littleEndian([7, 8, 9])
        talk(s)  // A
        s.beginTalk()
        s.sendAudio(b, seq: 3)
        s.endAudio()  // B is already queued when A's events arrive
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0, data: ["task_id": .number(1), "state": .string("active"),
                                                                      "title": .string("open safari")]))
        s.handle(Envelope(type: EventType.labelUpdated, ts: 0, data: ["label": .string("Thinking")]))
        audioError(s, fallback: true)  // B's transcription asks for the fallback
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [b])
    }

    @Test func aReleaseBetweenTheActiveTaskAndTheThinkingLabelKeepsTheNewRecording() async throws {
        let r = FakeRecognizer()
        let (s, _, _) = session(r)
        let b = PCMChunker.littleEndian([7, 8, 9])
        talk(s)  // A
        // B begins while A is being transcribed and is released after A's active task
        // but before the Thinking label that belongs to the same transcription.
        s.beginTalk()
        s.sendAudio(b, seq: 3)
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0, data: ["task_id": .number(1), "state": .string("active"),
                                                                      "title": .string("open safari")]))
        s.endAudio()  // B is released between A's two updates
        s.handle(Envelope(type: EventType.labelUpdated, ts: 1, data: ["label": .string("Thinking")]))
        audioError(s, fallback: true)  // B's transcription asks for the fallback
        try await waitFor { !r.heard.isEmpty }
        #expect(r.heard == [b])
    }

    @Test func withoutTheBrainsFlagNothingIsTranscribedHere() {
        let r = FakeRecognizer()
        let (s, sent, errors) = session(r)
        talk(s)
        audioError(s, fallback: nil)
        #expect(errors().count == 1 && r.heard.isEmpty)
        #expect(!sent().contains { $0.type == EventType.inputTextAppend })
    }

    @Test func aClientWithoutTheRecognizerKeepsNoAudio() {
        let (s, _, errors) = session(nil)
        talk(s)
        #expect(s.talkPCM.isEmpty)
        audioError(s, fallback: true)
        #expect(errors().count == 1)
    }

    @Test func eachPushToTalkStartsAFreshCopy() {
        let (s, _, _) = session(FakeRecognizer())
        talk(s)
        s.beginTalk()
        #expect(s.talkPCM.isEmpty)
        s.sendAudio(PCMChunker.littleEndian([7]), seq: 3)
        #expect(s.talkPCM == PCMChunker.littleEndian([7]))
        s.endAudio()
        s.sendAudio(PCMChunker.littleEndian([8]), seq: 4)  // after release (Live streams this way): not kept
        #expect(s.talkPCM == PCMChunker.littleEndian([7]))
    }
}
