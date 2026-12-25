import Foundation
import Testing
@testable import FreefallClient
import FreefallCore

@Test func newReminderOnlyTypesIntoAnEmptyEditor() {
    #expect(Executor.blankReminderEditor(role: "AXTextField", subrole: "", value: ""))
    #expect(Executor.blankReminderEditor(role: "AXTextArea", subrole: "", value: ""))
    #expect(!Executor.blankReminderEditor(role: "AXOutline", subrole: "", value: ""))
    #expect(!Executor.blankReminderEditor(role: "AXTextField", subrole: "AXSearchField", value: ""))
    #expect(!Executor.blankReminderEditor(role: "AXTextField", subrole: "AXSecureTextField", value: ""))
    #expect(!Executor.blankReminderEditor(role: "AXTextField", subrole: "", value: "existing"))
    #expect(!Executor.blankReminderEditor(role: "AXTextField", subrole: "", value: nil))
}

@Test func newReminderRequiresFrontProcess() {
    let ex = Executor(mode: .background)
    let result = ex.executeDraft(.press(keys: ["cmd", "n"]), mapping: nil, front: nil, destination: .reminders)
    #expect(!result.ok && result.error?.contains("destination changed") == true && ex.postedCount == 0)
}

@MainActor @Test func focusRefreshCanResendAnUnchangedState() {
    let session = ClientSession(config: SessionConfig())
    session.publishState(force: true)
    session.publishState(force: true)
    #expect(session.connection.sentEvents == 2)
}

@Test func voiceRestoresFocusOnlyWhenFreefallTookIt() {
    #expect(ClientSession.restoreVoiceFocus(front: 9, original: 3, own: 9))
    #expect(!ClientSession.restoreVoiceFocus(front: 8, original: 3, own: 9))
    #expect(!ClientSession.restoreVoiceFocus(front: 3, original: 3, own: 9))
    #expect(!ClientSession.restoreVoiceFocus(front: nil, original: 3, own: 9))
    #expect(!ClientSession.restoreVoiceFocus(front: 9, original: 9, own: 9))
}

@Test func reminderOpenCannotRedirectToAnotherApp() {
    let ex = Executor(mode: .background)
    var opens = 0
    ex.performOpen = { _, _ in opens += 1; return nil }
    #expect(!ex.executeDraft(.open(target: "Mail"), mapping: nil, front: nil, destination: .reminders).ok)
    ex.targetApp = "Notes"
    #expect(!ex.executeDraft(.open(target: "Reminders"), mapping: nil, front: nil, destination: .reminders).ok)
    #expect(opens == 0)
}

@Test func voiceInsertionProtectsSelectionAndVerifiesCaret() {
    let ex = Executor(mode: .background)
    ex.axTypeSettleTimeout = 0
    var value = "AB"
    var calls = 0
    var field = Executor.AXTextField(readValue: { value }, isSettable: { _ in true },
        set: { _, text in calls += 1; value = "A" + text + "B"; return true })
    field.readRange = { NSRange(location: 0, length: 2) }
    #expect(!ex.insertDictation("X", field: field, blank: false) { true }.ok)
    field.readRange = { NSRange(location: 1, length: 0) }
    #expect(!ex.insertDictation("X", field: field, blank: true) { true }.ok)
    #expect(!ex.insertDictation("X", field: field, blank: false) { false }.ok)
    #expect(calls == 0)
    #expect(ex.insertDictation("X", field: field, blank: false) { true }.ok)
    #expect(value == "AXB" && calls == 1)
    field.set = { _, _ in calls += 1; return true }
    #expect(!ex.insertDictation("Y", field: field, blank: false) { true }.ok)
    #expect(calls == 2)
}

@Test func voiceDraftOpensOnlyItsNamedDestination() {
    for app in [DraftApp.reminders, .notes, .textEdit] {
        let ex = Executor(mode: .background)
        var calls = 0
        ex.performOpen = { _, _ in calls += 1; return nil }
        #expect(!ex.executeDraft(.open(target: "Mail"), mapping: nil, front: nil, destination: app).ok)
        #expect(calls == 0)
    }
}

@Test func consecutiveDictationSeparatesSentencesAtTheCaret() {
    for previous in ["tomorrow.", "10 a.m.", "Ready?", "Yes!"] {
        let end = NSRange(location: previous.utf16.count, length: 0)
        #expect(Executor.joiningSentences("got it.", after: previous, at: end) == " got it.")
        #expect(Executor.joiningSentences(" got it.", after: previous, at: end) == " got it.")
        #expect(Executor.joiningSentences("!", after: previous, at: end) == "!")
        #expect(Executor.joiningSentences("X", after: previous, at: NSRange(location: 1, length: 0)) == "X")
    }
    #expect(Executor.joiningSentences("XYZ", after: "", at: nil) == "XYZ")
    #expect(Executor.joiningSentences("XYZ", after: "Hi. ", at: NSRange(location: 4, length: 0)) == "XYZ")
}

@Test func reminderMenuOnlyAcceptsPlainCommandN() {
    #expect(Executor.isNewItemShortcut(role: "AXMenuItem", key: "N", modifiers: 0))
    for flags in [1, 2, 4, 8, nil] {
        #expect(!Executor.isNewItemShortcut(role: "AXMenuItem", key: "n", modifiers: flags))
    }
    #expect(!Executor.isNewItemShortcut(role: "AXMenuItem", key: "D", modifiers: 0))
    #expect(!Executor.isNewItemShortcut(role: "AXButton", key: "n", modifiers: 0))
}
