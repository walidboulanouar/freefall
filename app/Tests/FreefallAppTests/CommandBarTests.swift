import AppKit
import SwiftUI
import Testing
@testable import FreefallApp
import FreefallClient

@MainActor @Test func commandBarStatesAndPreview() throws {
    _ = NSApplication.shared
    let suite = "ai.freefall.command-preview-tests"
    let store = try #require(UserDefaults(suiteName: suite))
    store.removePersistentDomain(forName: suite)
    defer { store.removePersistentDomain(forName: suite) }
    let s = AppState(store: store)
    s.keyIsSaved = { _ in true }
    s.chatgptSignIn = .missing
    s.provider = "Gemini"
    s.model = "gemini-3.1-flash-lite"
    s.driveConsent = true
    s.mode = .drive
    s.status = .connected
    s.brainReportsVoiceLocal = true
    s.brainReportsDecider = "local"
    s.tasks = []
    let bar = PopoverView(state: s)
    #expect(bar.statusText.0 == "Ready")
    s.listening = true
    #expect(bar.statusText.0 == "Listening")
    s.listening = false
    s.transcribing = true
    #expect(bar.statusText.0 == "Transcribing")
    s.transcribing = false
    s.label = .thinking
    #expect(bar.statusText.0 == "Planning")
    s.label = .idle
    s.commandResult = .error
    #expect(bar.statusText.0 == "Error")
    s.commandResult = .done
    #expect(bar.statusText.0 == "Completed")
    s.commandResult = nil
    guard let dir = ProcessInfo.processInfo.environment["FREEFALL_PREVIEW_DIR"] else { return }
    for dark in [false, true] {
        s.listening = !dark
        if dark {
            s.label = .working
            s.tasks = [TaskRecord(id: "1", title: "Open Chrome and find the search field",
                                  state: "active", started: Date(), mode: "drive",
                                  steps: [Step(id: "1", line: "open", text: "Opened Chrome", status: .done),
                                          Step(id: "2", line: "open", text: "Opened the website", status: .done)])]
            #expect(bar.statusText.0 == "Acting")
        }
        let host = NSHostingView(rootView: bar.background(P.surface).environment(\.colorScheme, dark ? .dark : .light))
        host.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        let size = host.fittingSize
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: .borderless, backing: .buffered, defer: false)
        window.appearance = host.appearance
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: rep)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: URL(fileURLWithPath: dir).appendingPathComponent(dark ? "Acting.png" : "Listening.png"))
    }
}
