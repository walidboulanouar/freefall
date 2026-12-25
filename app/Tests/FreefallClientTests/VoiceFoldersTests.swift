import Foundation
import Testing
@testable import FreefallClient

@Test func voiceFolderResolutionIsDirectAndDetectsAmbiguity() throws {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at: root) }
    let offers = root.appendingPathComponent("offers")
    let fidelity = offers.appendingPathComponent("fidelity")
    try fm.createDirectory(at: fidelity, withIntermediateDirectories: true)
    let context = VoiceFolders(previous: offers)
    #expect(context.candidates("Fidelity", finder: offers, desktop: root).map(\.path) == [fidelity.path])
    #expect(VoiceFolders().candidates("Fidelity", finder: root, desktop: nil).isEmpty)
    #expect(context.candidates("../offers", finder: nil, desktop: nil).isEmpty)
    try fm.createDirectory(at: root.appendingPathComponent("Fidelity"), withIntermediateDirectories: true)
    #expect(context.candidates("Fidelity", finder: root, desktop: root).count == 2)
}

@Test func finderVerificationChecksParentAndLocation() {
    let target = URL(fileURLWithPath: "/tmp/freefall-folder-test/offers/fidelity")
    #expect(VoiceFolders.showing(target, at: target.appendingPathComponent(".")))
    #expect(!VoiceFolders.showing(target, at: nil))
    #expect(!VoiceFolders.showing(target, at: URL(fileURLWithPath: "/tmp/freefall-folder-test/archive/fidelity")))
}
