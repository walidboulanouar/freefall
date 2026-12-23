import AppKit
import FreefallClient

/// A nonactivating, local-only question. Its lifetime is independent of a
/// recognizer instance, the overlay's animations, and the microphone timer.
final class VoiceQuestion: NSPanel {
    private let message = NSTextField(wrappingLabelWithString: "")
    private let dismiss = NSButton()
    private let tint = NSView()
    var onDismiss: (() -> Void)?

    init() {
        super.init(contentRect: NSRect(x: 0, y: 0, width: 440, height: 70),
                   styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        level = .statusBar
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        sharingType = .none
        hidesOnDeactivate = false
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        let surface = NSVisualEffectView(frame: NSRect(origin: .zero, size: frame.size))
        surface.material = .popover
        surface.state = .active
        surface.wantsLayer = true
        surface.layer?.cornerRadius = 16
        surface.layer?.masksToBounds = true
        contentView = surface
        message.font = .systemFont(ofSize: 14, weight: .medium)
        message.maximumNumberOfLines = 0
        dismiss.image = NSImage(systemSymbolName: "xmark.circle.fill", accessibilityDescription: "Dismiss question")
        dismiss.isBordered = false
        dismiss.setAccessibilityLabel("Dismiss question")
        dismiss.target = self
        dismiss.action = #selector(closeQuestion)
        tint.frame = surface.bounds
        tint.autoresizingMask = [.width, .height]
        tint.wantsLayer = true
        surface.addSubview(tint)
        surface.addSubview(message)
        surface.addSubview(dismiss)
    }

    @objc private func closeQuestion() { onDismiss?() }

    func present(_ text: String, below anchor: NSRect, colors: ReplyColors) {
        message.textColor = colors.text ?? .labelColor
        dismiss.contentTintColor = colors.text
        tint.layer?.backgroundColor = colors.background?.cgColor
        message.stringValue = text
        let width: CGFloat = 380
        let height = max(34, ceil(message.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: width,
                                                                           height: 10000)).height ?? 48))
        let size = NSSize(width: 440, height: height + 24)
        setFrame(NSRect(x: anchor.midX - size.width / 2, y: anchor.minY - size.height - 6,
                        width: size.width, height: size.height), display: true)
        message.frame = NSRect(x: 16, y: 12, width: width, height: height)
        dismiss.frame = NSRect(x: 400, y: size.height / 2 - 14, width: 28, height: 28)
        orderFrontRegardless()
    }
}
