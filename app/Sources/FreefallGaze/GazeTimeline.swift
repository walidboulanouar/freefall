import Foundation
import FreefallClient
import FreefallCore

/// A read-only, single-display join. Call on one queue with Freefall session seconds.
/// Keep frame geometry and timestamps only. Never read or retain JPEG data.
public final class GazeTimeline {
    public enum Intent { case this, pair, previous }

    public struct Hint {
        public let seq: UInt32
        public let pixel: CGPoint
        public let captured, gaze: Double
    }

    private let display: DisplayGeometry
    private var frames: [(seq: UInt32, time: Double)] = []
    private var mapping: Mapping?
    private var trail: [(point: CGPoint, time: Double)] = []
    private var fixations: [(point: CGPoint, time: Double, received: Double)] = []

    public init(display: DisplayGeometry) { self.display = display }

    /// Install this copy for the opted-in session. Release the timeline or
    /// restore the host's original events to detach. No extra frame producer.
    public func observing(_ events: SessionEvents) -> SessionEvents {
        var copy = events
        let forward = events.frame
        copy.frame = { [weak self] frame in
            self?.record(frame)
            forward(frame)
        }
        return copy
    }

    /// Reset on pause, detach, calibration change, tracking loss or a new session.
    public func reset() {
        mapping = nil
        frames.removeAll()
        trail.removeAll()
        fixations.removeAll()
    }

    /// Call from SessionEvents.frame for an explicitly selected full screen only.
    public func record(_ frame: CapturedFrame) {
        guard !frame.cropped, frame.windows == nil, frame.width > 0, frame.height > 0,
            let time = frame.captured, time <= frame.ts, frame.ts.isFinite
        else { return reset() }
        record(seq: frame.seq, captured: time, mapping: frame.mapping)
    }

    /// Synthetic stages use the same coordinate mapping as Freefall.
    public func record(seq: UInt32, captured: Double, mapping map: Mapping) {
        guard map.display == display, captured.isFinite, captured >= 0,
            display.widthPt > 0, display.heightPt > 0
        else { return reset() }
        if let last = frames.last, map != mapping || seq <= last.seq || captured < last.time { reset() }
        mapping = map
        frames.append((seq, captured))
        if frames.count > 128 { frames.removeFirst() }
        prune(at: captured)
    }

    private func distance(_ a: CGPoint, _ b: CGPoint) -> Double {
        hypot((a.x - b.x) * display.widthPt, (a.y - b.y) * display.heightPt) / max(display.widthPt, display.heightPt)
    }

    /// Positions are normalized from top left. A brief excursion needs new
    /// support before it can replace a fixation. Never clamp an off-screen look.
    public func observe(_ point: CGPoint?, captured: Double, received: Double) {
        guard let point, (0..<1).contains(point.x), (0..<1).contains(point.y),
            captured >= 0, (0...0.42).contains(received - captured)
        else { return reset() }
        if let last = trail.last {
            // Preserve at least 60 ms of evidence even with a 120 Hz source.
            guard captured - last.time >= 0.03 else { return }
            if captured - last.time > 0.2 { trail.removeAll() }
        }
        prune(at: received)
        trail.append((point, captured))
        if trail.count > 3 { trail.removeFirst() }
        guard trail.count == 3, captured - trail[0].time >= 0.06 else { return }
        let center = CGPoint(x: trail.map { $0.point.x }.sorted()[1], y: trail.map { $0.point.y }.sorted()[1])
        guard trail.allSatisfy({ distance($0.point, center) <= 1.0 / 12 }) else { return }
        fixations.append((center, captured, received))
        if fixations.count > 128 { fixations.removeFirst() }
    }

    private func prune(at now: Double) {
        frames.removeAll { now - $0.time > 3 }
        fixations.removeAll { now - $0.time > 3 }
    }

    /// Match at the word, even if its transcript arrives later. Use only
    /// frames already on screen then. Missing evidence yields no reference.
    public func resolve(_ intent: Intent, at word: Double, now: Double) -> [Hint] {
        guard let mapping, word >= 0, (0...3).contains(now - word) else { return [] }
        prune(at: now)
        var matches: [Hint] = []
        var latest: CGPoint?
        for look in fixations.reversed() where look.time <= word && look.received <= now {
            let age = word - look.time
            guard age <= (matches.isEmpty ? 0.35 : 2.5) else { break }
            if let latest, distance(latest, look.point) <= 1.0 / 6 { continue }
            guard let frame = frames.last(where: { $0.time <= look.time }),
                look.time - frame.time <= 0.22,
                let xy = mapping.toShot(
                    display.x + look.point.x * display.widthPt,
                    display.y + look.point.y * display.heightPt)
            else { return [] }
            matches.append(
                Hint(
                    seq: frame.seq, pixel: CGPoint(x: xy.x, y: xy.y),
                    captured: frame.time, gaze: look.time))
            if intent == .this { return matches }
            if matches.count == 2 { return intent == .pair ? matches.reversed() : [matches[1]] }
            latest = look.point
        }
        return []
    }
}
