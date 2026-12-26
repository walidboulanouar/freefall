import Foundation
import Testing
@testable import FreefallApp
@testable import FreefallClient
@testable import FreefallCore

/// Settings > Brain points at another computer. The screen, voice and app text
/// go to that computer, so the app names it and asks first, and never says
/// that they stay on this Mac, even when the model runs there too.
@MainActor
struct RemoteBrainDisclosureTests {
    private let remote = "ws://gpu-box.lan:8765/v1/session"
    private let name = "the brain at gpu-box.lan"

    /// A local model, with consent given while the brain was on this Mac.
    private func app() -> AppState {
        let s = onboardingState()
        s.provider = "Local"
        s.model = "qwen2.5vl:7b"
        s.brainURL = Freefall.defaultBrainURL
        s.ensureBrain = { _, _ in }  // no real brain
        s.consent = Disclosure.Consent(accepted: Set(s.recipients(includeLive: false)))
        return s
    }

    @Test func aLocalModelOnARemoteBrainDoesNotStayOnThisMac() {
        let s = app()
        #expect(s.recipients(includeLive: false).isEmpty && s.menuBarTitle == "Stays on this Mac")

        s.brainURL = remote

        #expect(s.recipients(includeLive: false) == [name])
        #expect(s.menuBarTitle == "Shared with \(name) when you ask")
        #expect(!s.sendingText.contains("stay on this Mac"))
        #expect(s.disclosureText.contains("to \(name), while it is running"))
        #expect(!s.disclosureText.contains("on this Mac only"))
        #expect(s.notesRecipient == name)
        #expect(OnboardingView(state: s, flow: .walked(to: .agent)).dataLine("Local") == "Data goes to \(name)")
    }

    @Test func aNewRemoteBrainIsAskedAboutBeforeAnySessionOpens() {
        let s = app()
        var asked = 0
        s.showDisclosure = { asked += 1 }
        #expect(s.disclosureAccepted)

        s.brainURL = remote
        s.connect()

        #expect(asked == 1 && s.needsDisclosure)
        #expect(s.session == nil && s.status == .off)
        s.consent.accept(s.shownRecipients)
        #expect(s.disclosureAccepted)
        s.brainURL = "ws://other-box.lan:8765/v1/session"  // another computer is another question
        #expect(!s.disclosureAccepted)
    }

    /// `voice_local` is about the brain's own computer.
    @Test func aRemoteBrainsLocalVoiceIsNotThisMacs() {
        let s = app()
        s.brainURL = remote
        s.consent.accept([name])
        var config = SessionConfig()
        config.brainURL = URL(string: remote)!
        let session = ClientSession(config: config)
        s.session = session
        s.wire(session)
        session.events.connected(SessionCreated(session: "s-far", provider: "ollama:qwen2.5vl:7b", decider: "local", voice_local: true))

        #expect(s.status == .connected && s.voiceStaysLocal)  // the brain still refuses Live
        #expect(!s.voiceStaysOnThisMac)
        #expect(!s.disclosureText.contains("Your voice stays on this Mac"))
        #expect(!s.sendingText.contains("stays on this Mac"))
        #expect(s.sendingText.contains("your screen, voice and app text"))
    }

    /// An address typed in Settings changes nothing about the open session.
    @Test func theOpenSessionsBrainIsNamedUntilTheNextConnect() {
        let s = app()
        s.session = ClientSession(config: SessionConfig())  // a brain on this Mac
        s.status = .connected
        s.brainURL = remote
        #expect(s.recipients(includeLive: false).isEmpty)
        s.connect()
        #expect(s.needsDisclosure && s.recipients(includeLive: false) == [name])
    }

    @Test func notesGoThroughTheRemoteBrainToTheModelsCompany() {
        let s = app()
        s.provider = "OpenAI"
        s.model = "gpt-6-luna"
        #expect(s.notesRecipient == "OpenAI")
        s.brainURL = remote
        #expect(s.notesRecipient == "OpenAI and \(name)")
    }
}
