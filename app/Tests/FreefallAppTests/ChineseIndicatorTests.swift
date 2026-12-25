import FreefallCore
import Testing
@testable import FreefallApp

@Suite struct ChineseIndicatorTests {
    @Test func voiceOnlyKeepsScreenLocal() {
        #expect(chineseIndicator(capture: .screen, targetApp: nil, recipients: ["OpenAI"], active: true,
                                 voiceLocal: false, voiceOnly: true) == "屏幕画面和应用文字留在本机，正在将语音发送给 OpenAI")
        #expect(chineseIndicator(capture: .app, targetApp: "Notes", recipients: ["OpenAI"], active: false,
                                 voiceLocal: false, voiceOnly: true) == "仅查看 Notes，内容留在本机，说话时仅将语音发送给 OpenAI")
    }

    @Test func missingSelectionAndLocalProcessingTakePrecedence() {
        #expect(chineseIndicator(capture: .app, targetApp: "", recipients: ["OpenAI"], active: true,
                                 voiceLocal: false, voiceOnly: true) == "请在设置中选择要共享的应用")
        #expect(chineseIndicator(capture: .screen, targetApp: nil, recipients: [], active: false,
                                 voiceLocal: false, voiceOnly: true) == "屏幕、语音和应用文字，仅在本机处理")
    }
}
