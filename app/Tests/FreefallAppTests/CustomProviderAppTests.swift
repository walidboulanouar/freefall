import Foundation
import FreefallClient
import FreefallCore
import Testing
@testable import FreefallApp

/// The custom provider slot in AppState: saved state, selecting it, the brain
/// launch environment and the disclosure.
@MainActor
@Suite struct CustomProviderAppTests {
    static let groq = CustomProvider(name: "Groq", baseURL: "https://api.groq.com/openai/v1",
                                     defaultModel: "llama-3.3-70b-versatile")

    func state(_ suite: String = "ai.freefall.app.custom-provider-tests") -> (AppState, UserDefaults) {
        KeychainStore.service = "ai.freefall.custom-provider-tests"
        AppState.keyPresence.clear()
        let store = UserDefaults(suiteName: suite)!
        store.removePersistentDomain(forName: suite)
        let s = AppState(store: store)
        s.keyIsSaved = { _ in false }
        s.applyBrainSettings = {}
        return (s, store)
    }

    @Test func savingTheSlotPersistsItAndCanBeSelected() {
        let (s, store) = state()
        #expect(s.customProvider == nil)
        #expect(!s.availableProviders.contains { $0.name == "Groq" })
        s.saveCustomProvider(Self.groq)
        #expect(s.customProvider == Self.groq)
        #expect(CustomProvider.load(from: store) == Self.groq)
        #expect(s.availableProviders.contains { $0.name == "Groq" && $0.vendor == "custom" })
        s.keyIsSaved = { $0 == CustomProvider.keyAccount }
        s.chooseModel("Groq")
        #expect(s.provider == "Groq")
        #expect(s.model == Self.groq.defaultModel)
        #expect(s.providerSpec == "custom:llama-3.3-70b-versatile")
        #expect(s.customEnvironment == [CustomProvider.baseURLEnvVar: Self.groq.baseURL])
        #expect(s.keyAccountsForBrain.contains(CustomProvider.keyAccount))
        #expect(s.missingKey == nil)
    }

    @Test func theSlotLoadsFromSavedDefaultsBeforeTheProviderLookup() {
        let suite = "ai.freefall.app.custom-provider-load"
        let store = UserDefaults(suiteName: suite)!
        store.removePersistentDomain(forName: suite)
        Self.groq.save(to: store)
        store.set("Groq", forKey: "provider")
        store.set(nil as String?, forKey: "model")
        let s = AppState(store: store)
        s.applyBrainSettings = {}
        #expect(s.customProvider == Self.groq)
        #expect(s.model == Self.groq.defaultModel)
        #expect(s.providerSpec == "custom:llama-3.3-70b-versatile")
    }

    @Test func theDisclosureNamesTheCustomHostAndLoopbackStaysLocal() {
        let (s, _) = state()
        s.saveCustomProvider(Self.groq)
        s.chooseModel("Groq")
        #expect(s.recipients(includeLive: false) == ["Groq (api.groq.com)"])
        #expect(s.disclosureText.contains("to Groq (api.groq.com)"))
        // A brain that reports its own custom planner is named the same way.
        s.brainReportsSpecs = ["custom:llama-3.3-70b-versatile"]
        #expect(s.recipients(includeLive: false) == ["Groq (api.groq.com)"])
        // A loopback custom server adds no recipient.
        let local = CustomProvider(name: "Lab vLLM", baseURL: "http://127.0.0.1:8000/v1", defaultModel: "qwen3-vl")
        s.saveCustomProvider(local)
        s.provider = "Lab vLLM"
        s.model = "qwen3-vl"
        s.brainReportsSpecs = ["custom:qwen3-vl"]
        #expect(s.recipients(includeLive: false).isEmpty)
        #expect(s.disclosureText.contains("on this Mac only"))
    }

    @Test func updatingAndRemovingTheSlotKeepsTheSelectionConsistent() {
        let (s, store) = state()
        s.keyIsSaved = { _ in true }
        s.saveCustomProvider(Self.groq)
        s.chooseModel("Groq")
        let renamed = CustomProvider(name: "Groq Cloud", baseURL: "https://api.groq.com/openai/v1",
                                     defaultModel: "qwen/qwen3-32b")
        s.saveCustomProvider(renamed)
        #expect(s.provider == "Groq Cloud")
        #expect(s.model == "qwen/qwen3-32b")  // followed the old default model
        #expect(CustomProvider.load(from: store) == renamed)
        s.removeCustomProvider()
        #expect(s.customProvider == nil && CustomProvider.load(from: store) == nil)
        #expect(s.provider == ModelChoice.defaultProvider)
        #expect(s.availableProviders.count == BrainLaunch.providers.count)
    }
}
