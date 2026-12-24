import Foundation
import FreefallCore
import Testing

@testable import FreefallClient
@testable import FreefallGaze

struct GazeTests {
    let display = DisplayGeometry(id: 7, x: -1440, y: 0, widthPt: 1440, heightPt: 900, scale: 2)
    func frame(_ seq: UInt32, _ t: Double) -> CapturedFrame {
        CapturedFrame(
            jpeg: Data(), seq: seq, ts: t + 0.19, width: 960, height: 600,
            display: display, captured: t)
    }

    func look(_ tracker: GazeTimeline, x: Double, at t: Double) {
        for offset in [-0.12, -0.06, 0.0] {
            tracker.observe(CGPoint(x: x + offset * 0.1, y: 0.5), captured: t + offset, received: t + offset + 0.2)
        }
    }

    @Test func referenceUsesExposureInsteadOfArrivalOrSentenceEnd() {
        let timeline = GazeTimeline(display: display)
        timeline.record(frame(11, 1))
        timeline.record(frame(12, 1.5))
        look(timeline, x: 0.25, at: 1.04)
        look(timeline, x: 0.75, at: 1.54)
        let first = timeline.resolve(.this, at: 1.07, now: 1.9)
        #expect(first.map(\.seq) == [11])
        #expect(abs((first.first?.pixel.x ?? -100) - 240) < 8)
        #expect(timeline.resolve(.pair, at: 1.6, now: 1.9).map(\.seq) == [11, 12])
        #expect(timeline.resolve(.previous, at: 1.6, now: 1.9).map(\.seq) == [11])
    }

    @Test func duplicateFixationsAndIsolatedOutliersDoNotMakeAPair() {
        let timeline = GazeTimeline(display: display)
        timeline.record(frame(1, 0.8))
        timeline.record(frame(2, 1))
        look(timeline, x: 0.5, at: 0.85)
        look(timeline, x: 0.52, at: 1.06)
        timeline.observe(CGPoint(x: 0.9, y: 0.2), captured: 1.12, received: 1.32)
        #expect(timeline.resolve(.pair, at: 1.15, now: 1.4).isEmpty)
        #expect(timeline.resolve(.this, at: 1.15, now: 1.4).first?.seq == 2)
        #expect(timeline.resolve(.this, at: 1.7, now: 1.8).isEmpty)
        #expect(timeline.resolve(.this, at: 1.15, now: 7).isEmpty)
    }

    @Test func neverRelabelNewPixelsOrUseFutureReadings() {
        let timeline = GazeTimeline(display: display)
        timeline.record(frame(1, 1.25))
        look(timeline, x: 0.3, at: 1.16)
        #expect(timeline.resolve(.this, at: 1.18, now: 1.55).isEmpty)
        timeline.record(frame(2, 1.4))
        look(timeline, x: 0.8, at: 1.52)
        #expect(timeline.resolve(.this, at: 1.31, now: 1.85).isEmpty)
        #expect(timeline.resolve(.this, at: 1.54, now: 1.85).first?.seq == 2)
        #expect(timeline.resolve(.this, at: .nan, now: 1.9).isEmpty)
    }

    @Test func scopeAndSignalLossDiscardPriorReferences() {
        for mode in 0...5 {
            let timeline = GazeTimeline(display: display)
            timeline.record(frame(1, 1))
            look(timeline, x: 0.6, at: 1.05)
            var changed = frame(2, 1.3)
            switch mode {
            case 0: changed.cropped = true
            case 1: changed.windows = 1
            case 2: changed.display.id = 8
            case 3: changed.captured = nil
            case 4: changed.width = 480
            default: timeline.observe(nil, captured: 1.25, received: 1.44)
            }
            timeline.record(changed)
            #expect(timeline.resolve(.this, at: 1.08, now: 1.6).isEmpty)
        }
    }

    @Test func calibrationRequiresNineDistinctUsableTargets() throws {
        let samples = GazeCalibration.targets.map { [Double($0.x) - 0.2, Double($0.y) + 0.1] }
        #expect(GazeCalibration(samples: Array(samples.dropFirst())) == nil)
        #expect(GazeCalibration(samples: Array(repeating: [0.2, 0.1], count: 9)) == nil)
        #expect(GazeCalibration(samples: Array(repeating: [Double.nan, 0.0], count: 9)) == nil)
        let fit = try #require(GazeCalibration(samples: samples))
        let p = try #require(fit.predict([0.5, 0.3]))
        #expect(abs(p.x - 0.7) < 0.025 && abs(p.y - 0.2) < 0.025)
        #expect(fit.predict([Double.nan, 0.3]) == nil)
        #expect(fit.predict([1]) == nil)
        #expect(fit.predict([-4, 0.1]) == nil)
    }

    @Test func neverJoinAcrossAResetOrRetainStaleSamples() {
        let timeline = GazeTimeline(display: display)
        timeline.record(frame(3, 1))
        look(timeline, x: 0.2, at: 1.02)
        timeline.reset()
        #expect(timeline.resolve(.this, at: 1.1, now: 1.4).isEmpty)
        timeline.record(frame(4, 1.6))
        for t in [1.58, 1.64, 1.70] {
            timeline.observe(CGPoint(x: 0.5, y: 0.6), captured: t, received: t + 0.5)
        }
        #expect(timeline.resolve(.this, at: 1.75, now: 2.3).isEmpty)
    }

    @Test func fitterIgnoresAnOutlierAndWaitsAfterEachTargetChange() {
        var sampler = GazeSampler(start: 0.0)
        for i in 0..<5 {
            let advanced = sampler.add([1, 1], at: Double(i) / 20)
            #expect(!advanced)
        }
        #expect(sampler.index == 0)
        for i in 0..<5 {
            let advance = sampler.add([i == 1 ? 100 : 1, 2], at: 1 + 0.06 * Double(i))
            #expect(advance == (i == 4))
        }
        #expect(sampler.index == 1)
        #expect(sampler.samples.first == [1, 2])
    }

    @Test func frameCallbackCanBeDetachedWithoutChangingTheHost() {
        let f = frame(1, 1)
        var events = SessionEvents()
        var count = 0
        events.frame = { _ in count += 1 }
        let host = events
        var plugin: GazeTimeline? = GazeTimeline(display: display)
        let reference = { [weak plugin] in plugin }
        events = plugin?.observing(host) ?? host
        events.frame(f)
        for t in [0.94, 1.0, 1.06] {
            plugin?.observe(CGPoint(x: 0.25, y: 0.5), captured: t, received: t + 0.1)
        }
        let result = plugin?.resolve(.this, at: 1.07, now: 1.2)
        #expect(result?.first?.seq == f.seq && result?.first?.pixel == CGPoint(x: 240, y: 300))
        plugin = nil
        #expect(reference() == nil)
        events.frame(frame(2, 1.5))
        #expect(count == 2 && f.jpeg.isEmpty)
        events = host
        events.frame(frame(3, 2))
        #expect(count == 3)
    }

    @Test func normalFrameRatesAndTemporaryJitterStillYieldARegion() {
        for hz in [15.0, 30.0, 60.0, 120.0] {
            let timeline = GazeTimeline(display: display)
            timeline.record(frame(15, 1))
            for i in 0...Int(hz * 0.2) {
                let t = 1.0 + Double(i) / hz
                let p = CGPoint(x: i.isMultiple(of: 2) ? 0.27 : 0.24, y: 0.49)
                timeline.observe(p, captured: t, received: t + 0.12)
            }
            #expect(timeline.resolve(.this, at: 1.22, now: 1.5).first?.seq == 15)
        }
    }

    @Test func calibrationRejectsAlmostConstantAndOneAxisFeatures() {
        let bad = GazeCalibration.targets.map { [Double($0.x), Double($0.x)] }
        #expect(GazeCalibration(samples: bad) == nil)
        var burst = GazeSampler(start: 0)
        for t in [1.0, 1.07, 1.14, 1.21, 1.28] { _ = burst.add([t, 0.1], at: t) }
        // A new dot never advances on samples still in the camera pipeline.
        for t in [1.32, 1.4, 1.46, 1.52, 1.6] { _ = burst.add([t, 0.1], at: t) }
        #expect(burst.index == 1)
    }
}
