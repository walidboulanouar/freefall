import AVFoundation
import AppKit
import FreefallCore
import FreefallGaze
import SwiftUI

/// The stage is synthetic. Its geometry and timestamps stand in for
/// SessionEvents.frame, and Space supplies a local reference time.
@MainActor
final class Experiment: ObservableObject {
    @Published var example = Replay.single
    @Published private(set) var status = ""
    @Published private(set) var cameraOn = false
    @Published private(set) var target: CGPoint?
    @Published private(set) var point: CGPoint?
    @Published private(set) var frozen: GazeTimeline.Hint?
    @Published private(set) var word: Double?
    private var clock = SessionClock()
    private var sampler = GazeSampler(start: 0)
    private var fit: GazeCalibration?
    private var camera: GazeCamera?
    private var timeline: GazeTimeline?
    private var timer: Timer?
    private var generation = 0
    private var sequence: UInt32 = 0
    let modelURL: URL?

    init(modelURL: URL? = nil) { self.modelURL = modelURL }

    func start(size: CGSize) {
        guard !cameraOn else { return }
        guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
            status = "Launch with app/scripts/gaze-demo.sh to use the camera."
            return
        }
        cameraOn = true
        status = "Waiting for camera permission…"
        let token = generation
        Task {
            let allowed = await AVCaptureDevice.requestAccess(for: .video)
            guard generation == token else { return }
            guard allowed, NSApp.isActive else {
                return stop("Camera unavailable. Check System Settings → Privacy & Security.")
            }
            let encoder: LocalEyeModel?
            do { encoder = try modelURL.map { try LocalEyeModel(compiledModel: $0) } } catch {
                return stop("Could not open the supplied model. Use a compatible compiled model.")
            }
            let display = DisplayGeometry(id: 1, x: 0, y: 0, widthPt: size.width, heightPt: size.height, scale: 1)
            let map = Mapping(shotW: Int(size.width), shotH: Int(size.height), display: display)
            clock = SessionClock()
            timeline = GazeTimeline(display: display)
            target = GazeCalibration.targets[0]
            status = "Look at dot 1 of 9"
            timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                Task { @MainActor in
                    guard let self, self.generation == token else { return }
                    self.sequence &+= 1
                    let now = self.clock.now()
                    self.timeline?.record(seq: self.sequence, captured: now, mapping: map)
                    if self.fit != nil && self.word == nil {
                        self.point = self.timeline?.resolve(.this, at: now, now: now).first?.pixel
                    }
                }
            }
            camera = GazeCamera(clock: clock, model: encoder)
            camera?.start(
                receive: { [weak self] features, time in
                    guard let self, generation == token else { return }
                    sample(features, time)
                },
                unavailable: { [weak self] in
                    guard let self, generation == token else { return }
                    stop("Built-in camera unavailable. Check camera access and try again.")
                })
        }
    }

    private func sample(_ features: [Double]?, _ time: Double) {
        let now = clock.now()
        let valid = (0...0.42).contains(now - time) ? features : nil
        if let fit {
            let p = valid.flatMap(fit.predict)
            timeline?.observe(p, captured: time, received: now)
            if p == nil { point = nil }
            return
        }
        let advanced = sampler.add(valid, at: time)
        if sampler.index < GazeCalibration.targets.count {
            if advanced { target = GazeCalibration.targets[sampler.index] }
            status = valid == nil ? "Keep one face and both eyes visible" : "Look at dot \(sampler.index + 1) of 9"
            return
        }
        guard let result = GazeCalibration(samples: sampler.samples) else {
            return stop("Calibration failed. Try again in even light.")
        }
        fit = result
        sampler = GazeSampler(start: 0)
        target = nil
        status = "Look at either card and press Space to mark “this”."
    }

    func mark() {
        guard fit != nil else { return }
        if word != nil {
            word = nil
            frozen = nil
            status = "Press Space to mark “this”."
            return
        }
        let t = clock.now()
        let token = generation
        word = t
        point = nil
        status = "Matching the sample to the marked time…"
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.42) { [weak self] in
            guard let self, generation == token, word == t else { return }
            frozen = timeline?.resolve(.this, at: t, now: clock.now()).first
            status =
                frozen.map {
                    String(
                        format: "Space %.2f s   ·   gaze %.2f s   ·   stage #%d at %.2f s", t, $0.gaze, $0.seq,
                        $0.captured)
                }
                ?? "No recent, stable estimate at that time. Press Space to resume."
        }
    }

    func stop(_ message: String = "") {
        generation += 1
        timer?.invalidate()
        timer = nil
        camera?.stop()
        camera = nil
        cameraOn = false
        timeline = nil
        point = nil
        frozen = nil
        target = nil
        word = nil
        fit = nil
        sampler = GazeSampler(start: 0)
        status = message
    }
}
