import AppKit
import FreefallCore

/// Local to one conversation. No directory listing or candidate paths go to the planner.
public struct VoiceFolders: Sendable {
    public var previous: URL?
    public var selection: URL?

    public init(previous: URL? = nil, selection: URL? = nil) {
        self.previous = previous
        self.selection = selection
    }

    static func showing(_ expected: URL, at location: URL?) -> Bool {
        guard let location, location.isFileURL, expected.isFileURL else { return false }
        return location.standardizedFileURL.resolvingSymlinksInPath().path ==
            expected.standardizedFileURL.resolvingSymlinksInPath().path
    }

    // Background opens need not change Finder's focused window. Require the
    // requested URL, or when AX omits it, a matching window title after
    // Finder accepted the exact directory URL from NSWorkspace.
    static func opened(_ expected: URL) -> Bool {
        guard let finder = Apps.find("com.apple.finder") else { return false }
        let root = AXNode.application(pid: finder.processIdentifier)
        AXUIElementSetMessagingTimeout(root.element, 0.15)
        return root.windows.contains { window in
            if let document = window.string(kAXDocumentAttribute),
               let url = URL(string: document), url.isFileURL {
                return showing(expected, at: url)
            }
            return window.title == expected.lastPathComponent
        }
    }

    static func finderLocation() -> URL? {
        guard let finder = Apps.find("com.apple.finder") else { return nil }
        let app = AXNode.application(pid: finder.processIdentifier)
        AXUIElementSetMessagingTimeout(app.element, 0.15)
        guard let window = app.node(kAXFocusedWindowAttribute) ?? app.windows.first,
              let document = window.string(kAXDocumentAttribute),
              let url = URL(string: document), url.isFileURL else { return nil }
        return url
    }

    func candidates(_ name: String, finder: URL?, desktop: URL?) -> [URL] {
        guard !name.isEmpty, !name.contains("/"), !name.contains(":"), !name.hasPrefix(".") else { return [] }
        var matches: [URL] = []
        for parent in [previous, finder, desktop].compactMap({ $0 }) {
            guard parent.isFileURL, let entries = try? FileManager.default.contentsOfDirectory(
                at: parent, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) else { continue }
            for item in entries where item.lastPathComponent.caseInsensitiveCompare(name) == .orderedSame {
                guard let info = try? item.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey, .isSymbolicLinkKey]),
                      info.isDirectory == true, info.isPackage != true, info.isSymbolicLink != true else { continue }
                let url = item.standardizedFileURL
                if !matches.contains(where: { $0.path == url.path }) { matches.append(url) }
            }
        }
        return matches
    }
}
