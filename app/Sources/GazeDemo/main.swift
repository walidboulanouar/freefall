import AppKit
import Foundation
import SwiftUI

if CommandLine.arguments.contains("--replay") {
    for example in Replay.allCases {
        let ids = example.run().map { "#\($0.seq)" }
        print(example.rawValue + ": " + (ids.isEmpty ? "no hint" : ids.joined(separator: ", ")))
    }
    exit(0)
}

@MainActor
final class DemoDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 840, height: 610),
        styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    private let demo: Experiment
    override init() {
        let args = CommandLine.arguments
        let path = args.firstIndex(of: "--model").flatMap { args.dropFirst($0 + 1).first }
        demo = Experiment(modelURL: path.map { URL(fileURLWithPath: $0) })
        super.init()
    }
    func applicationDidFinishLaunching(_ notification: Notification) {
        window.title = "Freefall · Gaze Demo"
        window.delegate = self
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: Stage(demo: demo))
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            if event.keyCode == 53 {
                self?.demo.stop()
                return nil
            }
            return event
        }
    }
    func windowDidMove(_ notification: Notification) {
        if demo.cameraOn { demo.stop("Window moved. Recalibrate to continue.") }
    }
    func windowDidResignKey(_ notification: Notification) { if demo.cameraOn { demo.stop() } }
    func windowWillClose(_ notification: Notification) {
        demo.stop()
        NSApp.terminate(nil)
    }
}

MainActor.assumeIsolated {
    let app = NSApplication.shared
    let delegate = DemoDelegate()
    app.delegate = delegate
    app.setActivationPolicy(.regular)
    withExtendedLifetime(delegate) { app.run() }
}
