import Foundation
import Testing
@testable import FreefallCore

/// `open "name"`: the line instant commands send for "open Safari" and
/// "open the Downloads folder" (src/freefall/instant.py).
@Suite struct OpenCommandTests {
    @Test func parses() throws {
        #expect(CommandParser.parse("open \"Safari\"")?.command == .open(target: "Safari"))
        #expect(CommandParser.parse("open \"~/Projects\"")?.command == .open(target: "~/Projects"))
        #expect(CommandParser.parse("open \"\"")?.command == nil)
        #expect(CommandParser.parse("Open the app and click Send") == nil)  // prose
        let c = Command.open(target: "Safari")
        #expect(c.verb == "open" && c.isMutating && c.point == nil)
        var held = HeldState()
        #expect(try EventPlanner.plan(c, mapping: nil, held: &held).isEmpty)  // no input events
    }

    let home = "/Homes/me"
    let folders: Set<String> = ["/Homes/me", "/Homes/me/Downloads", "/Homes/me/Desktop", "/Homes/me/Projects", "/Applications"]
    let apps: [String: [String]] = [
        "/Applications": ["Safari.app", "Visual Studio Code.app", "Notes.txt"],
        "/System/Applications": ["System Settings.app", "Notes.app"],
        "/System/Applications/Utilities": ["Terminal.app"],
    ]

    func resolve(_ name: String) -> OpenTarget? {
        OpenTarget.resolve(name, home: home, isFolder: { folders.contains($0) }, list: { apps[$0] ?? [] })
    }

    @Test func resolvesFoldersAndApps() {
        #expect(resolve("downloads") == .folder(path: "/Homes/me/Downloads"))
        #expect(resolve("Desktop") == .folder(path: "/Homes/me/Desktop"))
        #expect(resolve("home") == .folder(path: "/Homes/me"))
        #expect(resolve("applications") == .folder(path: "/Applications"))
        #expect(resolve("~/Projects") == .folder(path: "/Homes/me/Projects"))
        #expect(resolve("~") == .folder(path: "/Homes/me"))
        #expect(resolve("safari") == .app(path: "/Applications/Safari.app"))
        #expect(resolve("visual studio code") == .app(path: "/Applications/Visual Studio Code.app"))
        #expect(resolve("System Settings") == .app(path: "/System/Applications/System Settings.app"))
        #expect(resolve("terminal.app") == .app(path: "/System/Applications/Utilities/Terminal.app"))
        #expect(resolve("Notes") == .app(path: "/System/Applications/Notes.app"))  // never Notes.txt
    }

    @Test func refusesFilesMissingThingsAndTraversal() {
        #expect(resolve("Nonexistent") == nil)
        #expect(resolve("") == nil)
        #expect(resolve("~/Projects/../../../etc") == nil)  // standardized, not a known folder
        #expect(resolve("/etc/passwd") == nil)  // only plain folders, never files
        #expect(resolve("~/Downloads/../Desktop") == .folder(path: "/Homes/me/Desktop"))
        #expect(resolve("Utilities/Terminal") == nil)  // app names have no slash
        #expect(resolve("~someone") == nil)
    }

    @Test func linkURLPercentEncodesNonASCIIText() throws {
        let text = "https://www.google.com/search?q=智谱+GLM+Coding+Plan+圣诞+重置+优惠+after%3A2026-12-15"
        let url = try #require(try OpenTarget.linkURL(text))
        #expect(url.host == "www.google.com")
        #expect(url.absoluteString.contains("%E6%99%BA%E8%B0%B1"))
        // An existing %HH escape is kept exactly: after%3A must not become after%253A.
        #expect(url.absoluteString.contains("after%3A2026-12-15"))
        #expect(!url.absoluteString.contains("after%253A"))
        let q = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.first { $0.name == "q" }?.value
        #expect(q?.contains("after:2026-12-15") == true)
        #expect(q?.contains("智谱") == true)

        // Mixed escapes stay intact and the query still decodes to the same text.
        let mixed = "https://example.com/cb?next=https%3A%2F%2Fexample.com%2Fa%26b&x=%20中文%2F&y=a%25b"
        let m = try #require(try OpenTarget.linkURL(mixed))
        #expect(m.absoluteString.contains("next=https%3A%2F%2Fexample.com%2Fa%26b"))
        #expect(m.absoluteString.contains("x=%20%E4%B8%AD%E6%96%87%2F"))
        #expect(m.absoluteString.contains("y=a%25b"))

        // Still refused: control characters, credentials, whitespace, bad escapes, Unicode host.
        #expect(throws: OpenTarget.LinkError.self) { try OpenTarget.linkURL("https://example.com/a\u{0007}b") }
        #expect(throws: OpenTarget.LinkError.self) { try OpenTarget.linkURL("https://user:pass@example.com/") }
        #expect(throws: OpenTarget.LinkError.self) { try OpenTarget.linkURL("https://example.com/a b") }
        #expect(throws: OpenTarget.LinkError.self) { try OpenTarget.linkURL("https://example.com/%zz") }
        #expect(throws: OpenTarget.LinkError.self) { try OpenTarget.linkURL("https://例子.测试/路径") }
    }
}
