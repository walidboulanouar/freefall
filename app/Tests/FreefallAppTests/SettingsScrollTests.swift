import AppKit
import Testing
@testable import FreefallApp

/// The pane title belongs to the scrolling document. A transparent top inset
/// leaves a second, pinned title over the rows as they pass under it.
@MainActor
@Test func generalSettingsScrollsWithoutAPinnedHeading() throws {
    _ = NSApplication.shared
    let window = AppWindows.make("settings", state: onboardingState())
    let root = try #require(window.contentView)
    root.layoutSubtreeIfNeeded()

    func detailScroll(in view: NSView) -> NSScrollView? {
        if let scroll = view as? NSScrollView, scroll.bounds.width > root.bounds.width / 2 {
            return scroll
        }
        for child in view.subviews {
            if let scroll = detailScroll(in: child) { return scroll }
        }
        return nil
    }

    let scroll = try #require(detailScroll(in: root))
    let document = try #require(scroll.documentView)
    let clip = scroll.contentView
    let initial = clip.bounds.minY
    // Only window chrome can inset the top of the form.
    #expect(-initial <= root.safeAreaInsets.top + 1)
    #expect(document.bounds.height > clip.bounds.height)
    clip.scroll(to: NSPoint(x: clip.bounds.minX, y: initial + 100))
    scroll.reflectScrolledClipView(clip)
    #expect(clip.bounds.minY > initial + 90)
}
