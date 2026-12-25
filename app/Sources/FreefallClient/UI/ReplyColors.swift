import AppKit

/// User-selected colors only affect replies. Safety and permission prompts
/// retain their original contrast and status colors.
public struct ReplyColors: Equatable, Sendable {
    static let palette: [String: UInt32] = [
        "black": 0x111216, "white": 0xFFFFFF, "yellow": 0xFFE173,
        "blue": 0x2454BE, "green": 0x14764C, "orange": 0xFF8547,
        "teal": 0x007369, "pink": 0xFFB6D2, "purple": 0x6338A1,
        "red": 0xBE283E, "gray": 0x565C65
    ]
    public private(set) var names: [String: String] = [:]
    public var text: NSColor? { names["text"].flatMap { Self.palette[$0] }.map { NSColor(hex: $0) } }
    public var background: NSColor? { names["background"].flatMap { Self.palette[$0] }.map { NSColor(hex: $0) } }

    public init(_ colors: [String: String] = [:]) { apply(colors) }

    static func luminance(_ rgb: UInt32) -> Double {
        func linear(_ shift: Int) -> Double {
            let c = Double((rgb >> shift) & 255) / 255
            return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    }

    public mutating func apply(_ changes: [String: String]) {
        if changes["reset"] == "yes" { names = [:]; return }
        for key in ["text", "background"] {
            if let name = changes[key], Self.palette[name] != nil { names[key] = name }
        }
        let key = changes["text"] != nil ? "text" : "background"
        let other = key == "text" ? "background" : "text"
        guard let rgb = Self.palette[names[key] ?? ""] else { return }
        let brightness = Self.luminance(rgb) + 0.05
        if let color = Self.palette[names[other] ?? ""] {
            let second = Self.luminance(color) + 0.05
            if max(brightness, second) / min(brightness, second) >= 4.5 { return }
        }
        names[other] = brightness >= 0.24 ? "black" : "white"
    }
}
