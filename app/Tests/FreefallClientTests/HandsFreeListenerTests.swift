import CoreGraphics
import Testing
@testable import FreefallClient
@testable import FreefallCore

/// What hands-free does with each finished sentence.
@Suite struct HandsFreeListenerTests {
    final class Seen { var requests: [String] = []; var failures: [StreamingSpeech.Problem] = [] }

    func listener(_ seen: Seen) -> HandsFreeListener {
        let l = HandsFreeListener()
        l.onRequest = { seen.requests.append($0) }
        l.onFailure = { seen.failures.append($0) }
        return l
    }

    @Test func onlyAddressedSentencesBecomeRequests() {
        let seen = Seen(), l = listener(seen)
        l.handle(.words("what time is it"), follow: false)
        l.handle(.words("Freefall, open gmail.com"), follow: false)
        #expect(seen.requests == ["open gmail.com"])
    }

    @Test func aBareWakeWordTakesTheNextSentence() {
        let seen = Seen(), l = listener(seen)
        l.handle(.words("Freefall"), follow: false)
        #expect(seen.requests.isEmpty)
        l.handle(.words("open Notes"), follow: true)
        #expect(seen.requests == ["open Notes"])
    }

    @Test func problemsThatNeedTheUserStopListening() {
        let seen = Seen(), l = listener(seen)
        l.handle(.nothing(.noSpeech), follow: false)
        l.handle(.nothing(.failed), follow: false)
        #expect(seen.failures.isEmpty)
        l.handle(.nothing(.dictationOff), follow: false)
        #expect(seen.failures == [.dictationOff])
    }

    /// A hands-free sentence goes to the brain as speech (a stop word stops)
    /// with the pointer when it ended: there is no talk-key release.
    @Test func aSentenceIsSentAsSpeechWithThePointer() {
        var cfg = SessionConfig()
        cfg.mode = .dryRun
        cfg.inputTap = false
        cfg.captureEnabled = false
        let s = ClientSession(config: cfg, overlay: nil)
        var sent: [Envelope] = []
        s.connection.sentTap = { sent.append($0) }
        s.sendHeard("click", pointer: CGPoint(x: 600.4, y: 399.6))
        let text = sent.last { $0.type == EventType.inputTextAppend }
        #expect(text?.data["text"]?.string == "click")
        #expect(text?.data["spoken"]?.bool == true)
        #expect(text?.data["pointer"] == ["x": .number(600), "y": .number(400)])
    }
}
