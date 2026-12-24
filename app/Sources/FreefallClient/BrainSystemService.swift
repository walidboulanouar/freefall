import Foundation
import FreefallCore

/// The user LaunchAgent that keeps the Freefall brain running after the app
/// quits. The app writes the model and voice settings, then asks launchd to
/// keep that brain, the phone page, and Mac control available.
public enum BrainSystemService {
    public static let label = "ai.freefall.brain"
    public static let keychainService = "ai.freefall.service"
    public static let keychainAccount = "owner"

    public static var plistURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/LaunchAgents/\(label).plist")
    }

    public static var configURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Freefall/service.json")
    }

    public static var installed: Bool { FileManager.default.fileExists(atPath: plistURL.path) }

    public static func ownerToken() -> String? {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/security")
        p.arguments = ["find-generic-password", "-s", keychainService, "-a", keychainAccount, "-w"]
        let out = Pipe()
        p.standardOutput = out
        p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { return nil }
        p.waitUntilExit()
        guard p.terminationStatus == 0 else { return nil }
        let token = String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return token.count >= 32 ? token : nil
    }

    public static func saveOwnerToken(_ token: String) {
        let del = Process()
        del.executableURL = URL(fileURLWithPath: "/usr/bin/security")
        del.arguments = ["delete-generic-password", "-s", keychainService, "-a", keychainAccount]
        del.standardOutput = FileHandle.nullDevice
        del.standardError = FileHandle.nullDevice
        try? del.run()
        del.waitUntilExit()
        let add = Process()
        add.executableURL = URL(fileURLWithPath: "/usr/bin/security")
        add.arguments = ["add-generic-password", "-s", keychainService, "-a", keychainAccount, "-w", token]
        add.standardOutput = FileHandle.nullDevice
        add.standardError = FileHandle.nullDevice
        try? add.run()
        add.waitUntilExit()
    }

    public static func ensureToken() -> String {
        if let token = ownerToken() { return token }
        let token = BrainLaunch.newOwnerToken()
        saveOwnerToken(token)
        return token
    }

    public static func writeConfig(providerSpec: String, arguments: [String], port: Int) {
        var stt = "whisper:turbo"
        if let i = arguments.firstIndex(of: "--stt"), arguments.indices.contains(i + 1) {
            stt = arguments[i + 1]
        }
        let body: [String: Any] = [
            "host": "127.0.0.1",
            "port": port,
            "provider": providerSpec,
            "stt": stt,
            "phone": arguments.contains("--phone"),
            "phone_port": 8766,
            "arguments": arguments,
        ]
        let dir = configURL.deletingLastPathComponent()
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        if let data = try? JSONSerialization.data(withJSONObject: body, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: configURL, options: .atomic)
            try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: configURL.path)
        }
    }

    /// Ask the installed brain to install or restart the LaunchAgent.
    @discardableResult
    public static func install() -> Bool {
        guard let cmd = try? BrainProcess.tool(["service", "install"]) else { return false }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: cmd.executable)
        p.arguments = cmd.arguments
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { return false }
        p.waitUntilExit()
        return BrainProcess.listening(host: "127.0.0.1", port: 8765)
    }

    public static func stop() {
        guard let cmd = try? BrainProcess.tool(["service", "stop"]) else { return }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: cmd.executable)
        p.arguments = cmd.arguments
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try? p.run()
        p.waitUntilExit()
    }
}
