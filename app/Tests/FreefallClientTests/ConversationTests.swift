import Foundation
import Testing
@testable import FreefallClient

@MainActor @Test func pointerSpeedKeepsFinalClickSeparate() {
    let target = CGPoint(x: 800, y: 400)
    let slow = ClientSession.pointerPath(from: .zero, to: target, speed: .slow)
    let normal = ClientSession.pointerPath(from: .zero, to: target, speed: .normal)
    #expect(slow.count > normal.count && !normal.isEmpty)
    #expect(slow.allSatisfy { $0.x > 0 && $0.x < target.x && $0.y == $0.x / 2 })
    #expect(ClientSession.pointerPath(from: .zero, to: target, speed: .fast).isEmpty)
}

@Test func readableReplies() {
    var style = ReplyColors(["text": "yellow", "background": "black"])
    #expect(style.names == ["text": "yellow", "background": "black"])
    style.apply(["background": "yellow"])
    #expect(style.names["text"] == "black")
    style.apply(["reset": "yes"])
    #expect(style.names.isEmpty)
}

@MainActor @Test func discardOnlyFinishedAudio() {
    let audio = ClientSession.TalkAudio()
    audio.begin(keeping: true)
    audio.keep(Data([1, 2]))
    audio.discardFinished()
    #expect(audio.copy.count == 2)
    audio.end()
    audio.discardFinished()
    #expect(audio.copy.isEmpty)
}
