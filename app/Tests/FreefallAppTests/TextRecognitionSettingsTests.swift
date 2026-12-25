import Foundation
import FreefallClient
import FreefallCore
import Testing
@testable import FreefallApp

@MainActor
@Test func textRecognitionIsOnByDefaultAndPersists() throws {
    let suite = "ai.freefall.app.text-recognition-tests"
    let store = try #require(UserDefaults(suiteName: suite))
    store.removePersistentDomain(forName: suite)
    defer { store.removePersistentDomain(forName: suite) }
    let state = AppState(store: store)
    #expect(state.textRecognitionEnabled)
    state.textRecognitionEnabled = false
    #expect(store.object(forKey: "textRecognition") as? Bool == false)
    #expect(!AppState(store: store).textRecognitionEnabled)
    state.textRecognitionEnabled = true
    #expect(AppState(store: store).textRecognitionEnabled)
}

@MainActor
@Test func textRecognitionSettingIsPassedToNewSessions() throws {
    let suite = "ai.freefall.app.text-recognition-session-tests"
    let store = try #require(UserDefaults(suiteName: suite))
    store.removePersistentDomain(forName: suite)
    defer { store.removePersistentDomain(forName: suite) }
    store.set("OpenAI", forKey: "provider")
    store.set("gpt-6-luna", forKey: "model")
    let state = AppState(store: store)
    state.autoStartBrain = false
    let url = try #require(URL(string: "ws://127.0.0.1:8765/v1/session"))
    state.textRecognitionEnabled = false
    #expect(state.sessionConfig(at: url)?.textRecognitionEnabled == false)
    state.textRecognitionEnabled = true
    #expect(state.sessionConfig(at: url)?.textRecognitionEnabled == true)
}

@MainActor
@Test func changingTextRecognitionReconnectsOnlyWhenItChanges() throws {
    let suite = "ai.freefall.app.text-recognition-reconnect-tests"
    let store = try #require(UserDefaults(suiteName: suite))
    store.removePersistentDomain(forName: suite)
    defer { store.removePersistentDomain(forName: suite) }
    store.set("OpenAI", forKey: "provider")
    store.set("gpt-6-luna", forKey: "model")
    let state = AppState(store: store)
    state.autoStartBrain = true
    state.brainURL = "ws://127.0.0.1:8765/v1/session"
    state.consent = Disclosure.Consent(accepted: Set(state.recipients(includeLive: false)))
    #expect(state.disclosureAccepted)
    var starts = 0
    state.ensureBrain = { _, _ in starts += 1 }  // never starts a real brain
    state.session = ClientSession(config: SessionConfig())
    state.textRecognitionEnabled = false
    #expect(starts == 1)
    #expect(state.session == nil, "captureChanged reconnects the open session")
    state.session = ClientSession(config: SessionConfig())
    state.textRecognitionEnabled = false  // same value: no reconnect
    #expect(starts == 1)
    #expect(state.session != nil)
}
