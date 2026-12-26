import Foundation

/// An app, plain folder, web link or mail draft.
///
/// Pure: the file system is injected, so tests need no real apps. Paths
/// resolve only to existing plain folders (never a file, a package or a
/// program); names resolve to a well-known home folder ("downloads",
/// "desktop") or to `<name>.app` in the usual application folders,
/// case-insensitively. The client opens folders in Finder and apps with
/// NSWorkspace; nothing here launches anything.
public enum OpenTarget: Equatable, Sendable {
    case folder(path: String)
    case app(path: String)
    case link(url: URL, browser: URL?)

    public enum LinkError: String, Error {
        case scheme = "open_scheme_refused"
        case invalid = "open_invalid_url"
    }

    /// A refused scheme never falls through to an application lookup.
    public static func linkURL(_ name: String) throws -> URL? {
        let text = name.trimmingCharacters(in: .whitespaces)
        guard text.range(of: #"^[a-zA-Z][a-zA-Z0-9+.-]*:"#, options: .regularExpression) != nil else { return nil }
        let scheme = text.prefix { $0 != ":" }.lowercased()
        guard ["http", "https", "mailto"].contains(scheme) else { throw LinkError.scheme }
        guard text.count <= 200, !text.contains("\\"),
              let decoded = text.removingPercentEncoding,
              decoded.rangeOfCharacter(from: .controlCharacters) == nil,
              let encoded = URL(string: text, encodingInvalidCharacters: false) == nil
                  ? Self.percentEncodedLink(text) : text,
              let url = URL(string: encoded, encodingInvalidCharacters: false),
              let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.user == nil, parts.password == nil else { throw LinkError.invalid }
        if scheme == "mailto" {
            guard parts.host == nil, parts.fragment == nil,
                  parts.percentEncodedPath.range(of: #"^[^@/:,;?&%]+@[\w.-]+$"#, options: .regularExpression) != nil,
                  (parts.queryItems ?? []).allSatisfy({ ["subject", "body"].contains($0.name.lowercased()) && $0.value != nil })
            else { throw LinkError.invalid }
        } else {
            guard let host = parts.percentEncodedHost, !host.isEmpty, !host.contains("%"),
                  parts.port.map({ (1...65535).contains($0) }) ?? true else { throw LinkError.invalid }
        }
        return url
    }

    /// `text` with its non-ASCII characters percent-encoded (UTF-8) and every
    /// existing %HH escape left exactly as written. Foundation's
    /// `encodingInvalidCharacters:true` re-encodes those escapes (after%3A
    /// became after%253A), which changes the link. Nil when a % is not a valid
    /// escape, or the text carries a character a link may not hold (whitespace,
    /// quotes, angle brackets) — the same set Python's link_error refuses.
    static func percentEncodedLink(_ text: String) -> String? {
        var out = ""
        let scalars = Array(text.unicodeScalars)
        var i = 0
        while i < scalars.count {
            let s = scalars[i]
            if s == "%" {
                guard i + 2 < scalars.count, isHex(scalars[i + 1]), isHex(scalars[i + 2]) else { return nil }
                out.unicodeScalars.append(s)
                out.unicodeScalars.append(scalars[i + 1])
                out.unicodeScalars.append(scalars[i + 2])
                i += 3
                continue
            }
            if s.isASCII {
                if s.value < 0x20 || s.value == 0x7f { return nil }
                if " \t\n\r\"<>".unicodeScalars.contains(s) { return nil }
                out.unicodeScalars.append(s)
            } else {
                for b in String(s).utf8 { out += String(format: "%%%02X", b) }
            }
            i += 1
        }
        return out
    }

    private static func isHex(_ s: UnicodeScalar) -> Bool {
        switch s {
        case "0"..."9", "a"..."f", "A"..."F": return true
        default: return false
        }
    }

    /// Spoken folder names -> path under the home folder ("" = home itself),
    /// or an absolute path.
    public static let folders: [String: String] = [
        "home": "", "home folder": "", "desktop": "Desktop", "documents": "Documents", "downloads": "Downloads",
        "pictures": "Pictures", "music": "Music", "movies": "Movies", "public": "Public",
        "applications": "/Applications",
    ]

    public static func appDirectories(home: String) -> [String] {
        ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities",
         home + "/Applications"]
    }

    /// - Parameters:
    ///   - isFolder: true when `path` is an existing plain folder (not a package).
    ///   - list: the entry names of a directory.
    public static func resolve(_ name: String, home: String, isFolder: (String) -> Bool,
                               list: (String) -> [String]) -> OpenTarget? {
        let n = name.trimmingCharacters(in: .whitespaces)
        guard !n.isEmpty, !n.contains("\0") else { return nil }
        if n.hasPrefix("/") || n == "~" || n.hasPrefix("~/") {
            let raw = n.hasPrefix("~") ? home + n.dropFirst() : n
            let path = (raw as NSString).standardizingPath
            return isFolder(path) ? .folder(path: path) : nil
        }
        let low = n.lowercased()
        if let sub = folders[low] {
            let path = sub.hasPrefix("/") ? sub : sub.isEmpty ? home : home + "/" + sub
            if isFolder(path) { return .folder(path: path) }
        }
        guard !n.contains("/") else { return nil }
        let want = low.hasSuffix(".app") ? low : low + ".app"
        for dir in appDirectories(home: home) {
            if let hit = list(dir).first(where: { $0.lowercased() == want }) { return .app(path: dir + "/" + hit) }
        }
        return nil
    }
}
