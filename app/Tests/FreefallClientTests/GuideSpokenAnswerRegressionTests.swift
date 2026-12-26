import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

struct GuideSpokenAnswerRegressionTests {
    @MainActor @Test func writtenAnswerIsSpokenExactlyOnce() {
        var cfg = SessionConfig()
        cfg.mode = .guide
        let s = ClientSession(config: cfg)
        let fake = FakeSpeech()
        s.speaker = fake
        s.handle(Envelope(type: EventType.taskUpdated, ts: 0, data: ["task_id": "1", "state": "active"]))
        s.queue = [WireCommand(cmdID: "a", line: #"answer "2 + 2 is 4.""#, mode: "guide")]
        s.pump()
        #expect(fake.spoken == ["2 + 2 is 4."])
        s.say("2 + 2 is 4.")
        #expect(fake.spoken == ["2 + 2 is 4."])
    }
}
