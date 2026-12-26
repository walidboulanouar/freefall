import AppKit
import FreefallCore
import Testing
@testable import FreefallApp

// Run alone in a logged-in Mac session. All key events stay in this process.
@MainActor @Test(.enabled(if: ProcessInfo.processInfo.environment["FREEFALL_TEST_RECALL"] != nil))
func askFieldRestoresDraftAfterBrowsing() throws {
    let suite = "ai.freefall.recall." + UUID().uuidString
    let store = try #require(UserDefaults(suiteName: suite))
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(suite)
    let history = HistoryStore.enabled
    HistoryStore.enabled = false
    defer {
        HistoryStore.enabled = history
        store.removePersistentDomain(forName: suite)
        try? FileManager.default.removeItem(at: dir)
    }
    store.setPersistentDomain(["provider": "Local", "mode": "dry-run", "autoStartBrain": false], forName: suite)
    let state = AppState(store: store, memory: MemoryStore(directory: dir))
    state.readPermissions = { .init(screenRecording: true, accessibility: true, microphone: .allowed) }
    state.recordReadiness = { _ in }
    state.status = .connecting // Accept requests into the queue without opening a connection.
    let (older, newer, draft) = ("Open Calculator", "Open Calendar", "Find my notes")
    for request in [older, newer] { state.ask(request) }
    try #require(state.pendingText.map(\.text) == [older, newer])

    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.finishLaunching()
    app.activate(ignoringOtherApps: true)
    let deadline = Date(timeIntervalSinceNow: 2)
    while !app.isActive, let event = app.nextEvent(matching: .appKitDefined, until: deadline, inMode: .default, dequeue: true) {
        app.sendEvent(event)
    }
    let window = NSWindow(contentViewController: PopoverView(state: state).makeController())
    window.ignoresMouseEvents = true
    window.makeKeyAndOrderFront(nil)
    defer { window.orderOut(nil) }
    CommandBoxFocus.focusWhenReady(window)
    func settle() { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.3)) }
    settle()
    let editor = try #require(window.firstResponder as? NSTextView)
    try #require(window.isKeyWindow && editor.isFieldEditor)
    editor.insertText(draft, replacementRange: NSRange(location: NSNotFound, length: 0))
    settle()
    try #require(state.draft == draft)
    for (key, expected) in [(126, newer), (126, older), (125, newer), (125, draft)] {
        let chars = key == 126 ? "\u{f700}" : "\u{f701}"
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.function, .numericPad],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: UInt16(key)))
        app.sendEvent(event)
        settle()
        try #require(window.isKeyWindow && window.firstResponder === editor)
        print("\(key == 126 ? "Up" : "Down") | expected: \(expected) | field: \(editor.string)")
        #expect(editor.string == expected)
    }
    #expect(state.pendingText.map(\.text) == [older, newer])
}
