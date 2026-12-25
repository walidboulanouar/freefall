import AppKit
import Testing
@testable import FreefallApp

@Test func speechEndpointPreservesLeadInAndIgnoresSilence() {
    var clip = VoiceClip()
    let quiet = Data(count: 1920)
    let voiced = Data(repeating: 12, count: 1920)
    for _ in 0..<400 { clip.append(quiet) }
    #expect(!clip.started && !clip.complete)
    #expect(clip.chunks.count == 8)
    for _ in 0..<6 { clip.append(voiced) }
    for _ in 0..<10 { clip.append(quiet) }
    #expect(clip.started && !clip.complete)
    clip.append(voiced)
    for _ in 0..<14 { clip.append(quiet) }
    #expect(clip.complete)
    #expect(clip.chunks.contains(voiced))
}

@Test func handsFreeScreenCoordinates() {
    let size = CGSize(width: 158, height: 36)
    for x: CGFloat in [-1440, 0, 1440] {
        let screen = CGRect(x: x, y: 120, width: 1440, height: 900)
        for inset: CGFloat in [0, 38] {
            let visible = CGRect(x: x, y: 120, width: 1440, height: 876)
            let p = HandsFree.origin(frame: screen, visible: visible, inset: inset, size: size)
            #expect(p.x + 79 == screen.midX)
            #expect(p.y + 36 == screen.maxY - max(24, inset) - 6)
        }
    }
}

@Test func pausingDoesNotForgetVoiceConsent() throws {
    let suite = "ai.freefall.consent." + UUID().uuidString
    let store = try #require(UserDefaults(suiteName: suite))
    defer { store.removePersistentDomain(forName: suite) }
    #expect(HandsFree.needsExplanation(wake: false, defaults: store))
    store.set(true, forKey: "handsFreeConsent")
    #expect(!HandsFree.needsExplanation(wake: false, defaults: store))
    #expect(HandsFree.needsExplanation(wake: true, defaults: store))
    store.set(true, forKey: "handsFreeWakeConsent")
    store.set(false, forKey: "handsFreeWake")
    let reopened = try #require(UserDefaults(suiteName: suite))
    #expect(!HandsFree.needsExplanation(wake: true, defaults: reopened))
    #expect(!reopened.bool(forKey: "handsFreeWake"))
}

@Test func voiceApprovalRequiresCurrentChallenge() {
    #expect(HandsFree.controlAnswer("Approve 1234.", code: "1234") == true)
    #expect(HandsFree.controlAnswer("Approve 1 2 3 4", code: "1234") == true)
    for text in ["yes", "approve", "approve 4321", "do not approve 1234", "approve 1234 tomorrow"] {
        #expect(HandsFree.controlAnswer(text, code: "1234") == nil)
    }
    #expect(HandsFree.controlAnswer("approve 1234", code: nil) == nil)
    #expect(HandsFree.controlAnswer("Cancel task.", code: nil) == false)
}
