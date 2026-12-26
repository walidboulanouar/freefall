import AppKit
import Foundation
import SwiftUI
import FreefallClient
import Testing
@testable import FreefallCore
@testable import FreefallApp

@MainActor
struct LiveProviderTests {
    @Test func liveProviderPersistsWithoutChangingThePlannerOrStartingLive() {
        let state = onboardingState()
        state.provider = ChatGPTPlan.providerName
        state.model = "default"
        state.brainIsRunning = { true }
        state.brainReportsDecider = "local"
        state.consent = Disclosure.Consent(accepted: ["OpenAI"])
        let accepted = state.consent.stored
        var applied = 0
        state.applyBrainSettings = { applied += 1 }
        #expect(state.liveChoice == .gemini)
        #expect(state.liveProvider == "gemini-live:gemini-live-1")
        #expect(state.keyAccountsForBrain == ["GEMINI_API_KEY", "OPENAI_API_KEY"])
        state.liveChoice = .openAI
        #expect(state.liveProvider == "openai-realtime:gpt-realtime-2.1")
        #expect(state.provider == ChatGPTPlan.providerName && state.model == "default")
        #expect(state.consent.stored == accepted)
        #expect(state.recipients(includeLive: true) == ["OpenAI"])
        #expect(state.keyAccountsForBrain == ["OPENAI_API_KEY"])
        #expect(!state.live && !state.wantsLive && state.session == nil)
        #expect(AppState(store: state.defaults).liveChoice == .openAI)
        state.liveChoice = .openAI
        #expect(applied == 1)
        state.liveChoice = .gemini
        #expect(applied == 2 && state.liveProvider == LiveProviders.appDefault)
        #expect(state.shownRecipients == ["OpenAI"])
        #expect(state.recipients(includeLive: true).contains("Google"))
        #expect(!state.consent.covers(state.recipients(includeLive: true)))
    }

    @Test func openingSettingsPreservesSavedDuplex() throws {
        _ = NSApplication.shared
        let suite = "ai.freefall.tests.live.\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: suite))
        defer { store.removePersistentDomain(forName: suite) }
        let saved = "gemini-duplex:gemini-live-duplex-1"
        store.set(saved, forKey: "liveProvider")
        store.set(ChatGPTPlan.providerName, forKey: "provider")
        let state = AppState(store: store)
        state.chatgptSignIn = .chatgpt
        state.agentAccounts = [.codex: .signedIn, .claude: .missing, .antigravity: .missing]
        var queried: Set<String> = []
        state.keyIsSaved = { account in
            queried.insert(account)
            return false
        }
        state.brainIsRunning = { true }
        state.applyBrainSettings = { Issue.record("Opening the picker must not restart the brain") }

        let host = NSHostingView(rootView: SettingsView(state: state, pane: .models))
        host.setFrameSize(host.fittingSize)
        host.layoutSubtreeIfNeeded()
        #expect(queried.contains("GEMINI_API_KEY"), "Models should show the key status for the saved Live provider")
        #expect(state.liveProvider == saved)
        #expect(store.string(forKey: "liveProvider") == saved)
        #expect(state.keyAccountsForBrain == ["GEMINI_API_KEY", "OPENAI_API_KEY"])
        #expect(!state.live && !state.wantsLive)
    }

    @Test func duplexIsDistinctAndDoesNotRestartForTheSameKey() {
        let state = onboardingState()
        state.brainIsRunning = { true }
        state.applyBrainSettings = { Issue.record("Both Gemini choices use the same key") }
        state.liveChoice = .duplex
        let loaded = AppState(store: state.defaults)
        #expect(loaded.liveChoice == .duplex)
        loaded.liveChoice = .duplex
        #expect(loaded.liveProvider == "gemini-duplex:gemini-live-duplex-1")
        state.liveChoice = .gemini
        #expect(state.liveProvider == "gemini-live:gemini-live-1")
    }

    @Test func liveProviderKeepsExistingModelOverridesAndAvoidsUnneededRestarts() {
        let state = onboardingState()
        state.defaults.set("realtime:custom", forKey: "liveProvider")
        let loaded = AppState(store: state.defaults)
        var applied = 0
        loaded.brainIsRunning = { true }
        loaded.applyBrainSettings = { applied += 1 }
        #expect(loaded.liveChoice == .openAI)
        loaded.liveChoice = .openAI
        #expect(loaded.liveProvider == "realtime:custom")
        loaded.provider = "Gemini"  // The planner already needs this key.
        loaded.liveChoice = .gemini
        #expect(loaded.liveChoice == .gemini && applied == 0)
    }

    @Test func liveProviderCannotChangeDuringUseOrConsent() {
        let state = onboardingState()
        state.applyBrainSettings = { Issue.record("Unexpected restart") }
        state.live = true
        state.liveChoice = .openAI
        state.live = false
        state.wantsLive = true
        state.liveChoice = .openAI
        state.wantsLive = false
        state.listening = true
        state.liveChoice = .openAI
        state.listening = false
        state.status = .connecting
        state.liveChoice = .openAI
        state.status = .connected
        state.needsDisclosure = true
        state.liveChoice = .openAI
        state.needsDisclosure = false
        state.demo = .running
        state.liveChoice = .openAI
        state.demo = .idle
        state.firstLook = true
        state.liveChoice = .openAI
        state.firstLook = false
        state.label = .thinking
        state.liveChoice = .openAI
        state.label = .idle
        state.brainSession = "current"
        state.tasks = [TaskRecord(id: "1", run: "current/1", title: "Busy", state: "queued", started: Date(), mode: "background")]
        state.liveChoice = .openAI
        state.tasks[0].state = "active"
        state.liveChoice = .openAI
        state.tasks.removeAll()
        state.pendingText = ["Waiting for a connection"]
        state.liveChoice = .openAI
        #expect(state.liveChoice == .gemini)
    }

    @Test func unfinishedHistoryFromAnEarlierSessionDoesNotLockThePicker() {
        let state = onboardingState()
        state.status = .connected
        state.brainSession = "current"
        state.tasks = [
            TaskRecord(id: "1", run: "previous/1", title: "Old", state: "active", started: Date(), mode: "background"),
            TaskRecord(id: "2", run: "previous/2", title: "Older", state: "queued", started: Date(), mode: "background"),
        ]
        #expect(state.canChangeLiveProvider)
        state.liveChoice = .openAI
        #expect(state.liveChoice == .openAI)
        #expect(state.tasks.map(\.state) == ["active", "queued"])
    }

    @Test func externalLiveServersKeepTheirOwnKeysAndSession() {
        let state = onboardingState()
        state.applyBrainSettings = { Issue.record("An external brain manages its own keys") }
        state.brainURL = "wss://brain.example.com/v1/session"
        state.brainIsRunning = { true }  // the previous local process is still exiting
        #expect(!state.liveUsesKeychain)
        state.liveChoice = .openAI
        #expect(state.liveChoice == .openAI && state.session == nil)

        state.brainIsRunning = { false }
        state.brainURL = Freefall.defaultBrainURL
        state.autoStartBrain = false
        #expect(!state.liveUsesKeychain)
        state.autoStartBrain = true
        #expect(state.liveUsesKeychain)
        let session = ClientSession(config: SessionConfig())
        state.brainIsRunning = { true }  // another local process is still exiting
        state.session = session  // a local server the app did not start
        state.status = .connected
        #expect(!state.liveUsesKeychain)
        state.liveChoice = .gemini
        #expect(state.liveChoice == .gemini && state.session === session)
    }

    @Test func savingALocalKeyCannotFixAnExternalLiveServer() {
        let state = onboardingState()
        state.brainURL = "wss://brain.example.com/v1/session"
        state.liveError = "Live needs a Gemini API key"
        state.keySaved(account: "GEMINI_API_KEY")
        #expect(state.liveError == "Live needs a Gemini API key")
    }

    @Test func aProviderChangeClearsOnlyThePreviousLiveError() {
        let state = onboardingState()
        state.liveError = "Live needs a Gemini API key"
        state.keySaved(account: "OPENAI_API_KEY")
        #expect(state.liveError != nil)
        state.keySaved(account: "GEMINI_API_KEY")
        #expect(state.liveError == nil)
        state.liveError = "live session closed"
        state.keySaved(account: "GEMINI_API_KEY")
        #expect(state.liveError != nil)
        state.liveChoice = .openAI
        #expect(state.liveError == nil && !state.live)
    }
}
