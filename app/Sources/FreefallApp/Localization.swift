import FreefallCore
import Foundation

/// Localize presentation strings only. Protocol values and user text stay unchanged.
func uiText(_ english: String) -> String {
    Bundle.main.localizedString(forKey: english, value: english, table: nil)
}

var simplifiedChinese: Bool {
    Bundle.main.preferredLocalizations.first == "zh-Hans"
}

/// Keep the same precedence as Disclosure.indicator, including private mode without a selection.
func chineseIndicator(capture: CaptureMode, targetApp: String?, recipients: [String],
                      active: Bool, voiceLocal: Bool, voiceOnly: Bool) -> String {
    let source: String
    let local: String
    switch capture {
    case .app:
        guard let app = targetApp, !app.isEmpty else { return "请在设置中选择要共享的应用" }
        source = "仅共享 " + app
        local = "仅查看 " + app + "，内容留在本机"
    case .screen:
        source = voiceLocal ? "屏幕和应用文字" : "屏幕、语音和应用文字"
        local = "屏幕画面和应用文字留在本机"
    }
    if recipients.isEmpty { return source + "，仅在本机处理" }
    let names = recipients.joined(separator: "、")
    if voiceOnly {
        return local + (active ? "，正在将语音发送给 " : "，说话时仅将语音发送给 ") + names
    }
    return source + (active ? "，正在发送给 " : "，提问时发送给 ") + names
        + (voiceLocal ? "，语音留在本机" : "")
}
