import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

@MainActor struct GuideSpokenAnswerRegressionTests {
    private let reply = "2 + 2 is 4."

    private func session(mode: InputMode = .guide) -> (ClientSession, FakeSpeech) {
        var cfg = SessionConfig()
        cfg.mode = mode
        let s = ClientSession(config: cfg)
        let fake = FakeSpeech()
        s.speaker = fake
        task(s, "1")
        return (s, fake)
    }

    private func task(_ s: ClientSession, _ id: String, state: String = "active") {
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0,
                          data: ["task_id": .string(id), "state": .string(state)]))
    }

    private func answer(_ s: ClientSession, id: String = "a", mode: String = "guide") {
        s.queue = [WireCommand(cmdID: id, line: #"answer "2 + 2 is 4.""#, mode: mode)]
        s.pump()
    }

    private func say(_ s: ClientSession, _ text: String) {
        s.handle(Envelope(type: EventType.say, ts: 0, data: ["text": .string(text)]))
    }

    @Test func writtenAnswerIsSpokenExactlyOnce() {
        let (s, fake) = session()
        answer(s)
        #expect(fake.spoken == [reply])
        say(s, reply)
        #expect(fake.spoken == [reply])
    }

    @Test func explicitSayBeforeAnswerIsNotRepeated() {
        let (s, fake) = session()
        say(s, reply)
        answer(s)
        #expect(fake.spoken == [reply])
        say(s, "Here is another detail.")
        #expect(fake.spoken == [reply, "Here is another detail."])
    }

    @Test func repeatedAnswerOnNewOrReactivatedTaskSpeaksAgain() {
        let (s, fake) = session()
        answer(s)
        task(s, "1", state: "done")
        task(s, "2")
        answer(s, id: "b")
        task(s, "2", state: "done")
        task(s, "1")
        answer(s, id: "c")
        #expect(fake.spoken == [reply, reply, reply])
    }

    @Test func repeatedTaskUpdateDoesNotResetDeduplication() {
        let (s, fake) = session()
        answer(s)
        task(s, "1")
        say(s, reply)
        #expect(fake.spoken == [reply])
    }

    @Test func stoppedLiveAndInactiveTasksStaySilent() {
        let (s, fake) = session()
        s.handle(Envelope(type: EventType.liveState, ts: 0, data: ["on": true]))
        answer(s)
        say(s, reply)
        #expect(fake.spoken.isEmpty)
        s.handle(Envelope(type: EventType.liveState, ts: 0, data: ["on": false]))
        s.userStop()
        answer(s, id: "b")
        say(s, reply)
        #expect(fake.spoken.isEmpty)
        #expect(fake.stops == 1)
        s.resumeInput()
        task(s, "1", state: "done")
        answer(s, id: "c")
        #expect(fake.spoken.isEmpty)
    }

    @Test func disabledSpeechAndOtherModesAreUnchanged() {
        let (guide, fake) = session()
        guide.speaker = nil
        answer(guide)
        say(guide, reply)
        #expect(fake.spoken.isEmpty)
        let (dry, dryVoice) = session(mode: .dryRun)
        answer(dry, mode: "dry-run")
        #expect(dryVoice.spoken.isEmpty)
        say(dry, reply)
        #expect(dryVoice.spoken == [reply])
    }

    @Test func refusedAnswerDoesNotSpeak() {
        let (s, fake) = session()
        answer(s, mode: "background")
        #expect(fake.spoken.isEmpty)
    }

    @Test func cloudVoiceOnlyReceivesExplicitSay() async {
        let (s, _) = session()
        let requests = GuideTests.Box<[URLRequest]>([])
        let cloud = OpenAISpeech(key: "synthetic-test-key", sink: FakeSink(),
                                 fetch: GuideTests.slowFetch([Data(repeating: 0, count: 4800)],
                                                             gap: 0, requests: requests))
        s.speaker = cloud
        answer(s)
        say(s, "Explicit local fixture.")
        await GuideTests().waitUntil { !requests.value.isEmpty }
        cloud.stop()
        #expect(requests.value.count == 1)
        let body = requests.value.first?.httpBody.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
        #expect(body?["input"] as? String == "Explicit local fixture.")
    }
}
