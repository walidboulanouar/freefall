import Foundation
import FreefallCore
import Testing
@testable import FreefallApp

@MainActor
@Test func openMemoryListReflectsANewTask() throws {
    let suite = "freefall.open-memory.\(UUID().uuidString)"
    let defaults = try #require(UserDefaults(suiteName: suite))
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(suite)
    defer {
        defaults.removePersistentDomain(forName: suite)
        try? FileManager.default.removeItem(at: dir)
    }
    defaults.set("Demo", forKey: "provider")
    let state = AppState(store: defaults, memory: MemoryStore(directory: dir))
    state.companion.memoryEnabled = true
    let settings = SettingsView(state: state)
    #expect(settings.memoryContents.isEmpty)

    let task = "I prefer a weekly report"
    state.taskUpdated(TaskUpdated(taskID: "1", state: "active", title: task, origin: "user"))
    try #require(state.memoryContext.contains(task))
    try #require(MemoryStore(directory: dir).contents.tasks.map(\.text) == [task])
    #expect(settings.memoryContents.tasks.map(\.text) == [task])
    #expect(settings.memoryContents.preferences.map(\.text) == [task])
}
