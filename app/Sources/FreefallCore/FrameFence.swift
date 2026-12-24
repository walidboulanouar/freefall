import Foundation

/// How strictly the client compares a command with the screen as it is now
/// (session.created `fence`; `freefall serve --fence`).
public enum FenceMode: String, Codable, CaseIterable, Sendable {
    /// Pointer lines: refused when the focused window changed, or when the
    /// screen changed around their target. Key and scroll lines: refused when
    /// the focused window changed.
    case on
    /// As `on`, and a pointer or element line is refused after any newer changed frame.
    case strict
    case off
}

/// The two generations a frame was captured in, sent with it
/// (`media.frame.meta`) and returned by the brain with every command the
/// model wrote from that frame.
public struct FenceStamp: Equatable, Sendable {
    public var frame: UInt64
    public var focus: UInt64
    public init(frame: UInt64, focus: UInt64) {
        self.frame = frame
        self.focus = focus
    }
}

/// The window input goes to: its app and window number (0: no window).
public struct FocusedWindow: Equatable, Sendable {
    public var pid: Int32
    public var window: Int
    public init(pid: Int32, window: Int) {
        self.pid = pid
        self.window = window
    }
}

/// What a command needs to be still true when it runs.
public enum FenceClass: Equatable, Sendable {
    /// Lands on what is drawn at these screenshot pixels.
    case pointer([(x: Int, y: Int)])
    /// The client re-reads the element right before it acts.
    case element
    /// Goes to whatever has the focus.
    case focus
    /// Posts no input, or lets go of held input: always runs.
    case free

    public static func == (a: FenceClass, b: FenceClass) -> Bool {
        switch (a, b) {
        case (.pointer(let p), .pointer(let q)): return p.elementsEqual(q) { $0 == $1 }
        case (.element, .element), (.focus, .focus), (.free, .free): return true
        default: return false
        }
    }
}

extension Command {
    /// `pointer`: where the pointer is, in screenshot pixels (`hold mouse`
    /// presses there). `dragging`: a mouse button is held, so a `move` is part
    /// of a drag already begun.
    public func fenceClass(pointer: (x: Int, y: Int)?, dragging: Bool) -> FenceClass {
        switch self {
        case .click(let x, let y, _, _), .double(let x, let y): return .pointer([(x, y)])
        case .drag(let x1, let y1, let x2, let y2): return .pointer([(x1, y1), (x2, y2)])
        case .holdMouse: return pointer.map { .pointer([$0]) } ?? .focus
        case .move: return dragging ? .free : .focus
        case .type, .press, .hold, .scroll: return .focus
        case .pressElement, .typeElement, .focusElement: return .element
        case .release, .releaseMouse, .wait, .inspect, .say, .done, .note, .taskAdd, .taskActivate, .taskDone,
             .open, .copyRegion, .pointAt, .pointElement, .draw, .clearInk:
            return .free
        }
    }
}

/// Refuses a command planned on a screen that is no longer there.
///
/// `frameGenID` grows with every changed frame, change of the focused window
/// and input by the user; `focusGenID` only with the last two. Each frame
/// carries both numbers as they were when its pixels were captured, and a
/// command carries those of the frame it was planned on. Whatever cannot be
/// decided (no numbers) is refused.
///
/// Freefall's own actions are not a reason to refuse the next line of the
/// same plan: the change they make close to where they acted, and the focus
/// they move, are recorded as expected.
///
/// Pure bookkeeping, no screen access. Used from the capture queue, the
/// executor's queue and the main thread: one lock.
public final class FrameFence: @unchecked Sendable {
    public enum Reason: String, Sendable {
        case windowChanged = "window_changed"
        case userInput = "user_input"
        case targetChanged = "target_changed"
        case frameChanged = "frame_changed"
        case noGeneration = "no_generation"
    }

    /// A change this close to a target (screenshot pixels) refuses the line,
    /// as in `FrameHistory.isStale`.
    public static let radius = 48
    /// How long after one of our actions the change it causes is expected (s).
    public static let echo = 1.0
    /// `open` launches apps, which takes longer.
    public static let openEcho = 3.0

    private let lock = NSLock()
    private let cols: Int, rows: Int
    private var _mode: FenceMode = .off
    private var frameGen: UInt64 = 0
    private var focusGen: UInt64 = 0
    /// The frame generation in which each grid cell last changed by itself.
    private var changedIn: [UInt64]
    /// What the generations were before each step, for frames captured
    /// before it and processed after.
    private var steps: [(t: Double, before: FenceStamp)] = []
    private var focused: FocusedWindow?
    private var focusReason: Reason = .windowChanged
    private var _inputPID: Int32?

    /// Where one of our actions shows on screen (global points). `line`:
    /// typed text, which appears along the whole line of the field.
    private struct Spot {
        var x: Double, y: Double
        var line = false
    }

    private struct Own {
        var start: Double
        var end: Double?
        var spots: [Spot]
        var pids: Set<Int32>
        /// Any app may come to the front (`open`, a shortcut).
        var anyFocus: Bool
        var echo: Double
        func covers(_ t: Double) -> Bool { t >= start && t <= (end ?? .infinity) + echo }
    }
    private var own: [Own] = []
    private var lastPoint: (x: Double, y: Double)?

    public init(cols: Int, rows: Int) {
        self.cols = cols
        self.rows = rows
        changedIn = [UInt64](repeating: 0, count: cols * rows)
    }

    public var mode: FenceMode {
        get { lock.withLock { _mode } }
        set { lock.withLock { _mode = newValue } }
    }
    public var frameGenID: UInt64 { lock.withLock { frameGen } }
    public var focusGenID: UInt64 { lock.withLock { focusGen } }
    /// The app Background input last went to, for the focus probe.
    public var inputPID: Int32? { lock.withLock { _inputPID } }

    // MARK: What happened

    /// A changed frame: `before` and `now` are its and the previous frame's
    /// luma grids (`before` nil: nothing to compare with, all of it changed).
    public func frameChanged(from before: [UInt8]?, to now: [UInt8], threshold: Int, at t: Double, mapping: Mapping) {
        lock.withLock {
            step(t)
            frameGen += 1
            guard let before, before.count == now.count, now.count == changedIn.count else {
                changedIn = [UInt64](repeating: frameGen, count: changedIn.count)
                return
            }
            let expected = own.filter { $0.covers(t) }.flatMap(\.spots).compactMap { spot -> Box? in
                guard let p = mapping.toShot(spot.x, spot.y) else { return nil }
                return spot.line ? Box(cols: 0...(cols - 1), rows: cells(around: p, mapping, radius: Self.radius / 2).rows)
                    : cells(around: p, mapping)
            }
            for i in 0..<now.count where abs(Int(now[i]) - Int(before[i])) > threshold {
                let c = i % cols, r = i / cols
                if !expected.contains(where: { $0.cols.contains(c) && $0.rows.contains(r) }) { changedIn[i] = frameGen }
            }
        }
    }

    /// The window input goes to, read at `t`; nil: could not tell. The first
    /// reading only sets the baseline. True when it counts as a change.
    @discardableResult
    public func focusSeen(_ now: FocusedWindow?, at t: Double) -> Bool {
        lock.withLock {
            guard let now, now != focused else { return false }
            let old = focused
            focused = now
            guard let old else { return false }
            let expected = own.contains { $0.covers(t) && ($0.anyFocus || now.pid == old.pid || $0.pids.contains(now.pid)) }
            if !expected { focusStep(t, .windowChanged) }
            return !expected
        }
    }

    /// The user clicked, typed or scrolled where input goes. Never called for
    /// events Freefall posted (`Freefall.eventTag`).
    public func userInput(at t: Double) {
        lock.withLock { focusStep(t, .userInput) }
    }

    /// Freefall starts to act at `points` (global, the last one where the
    /// pointer ends), in the apps `pids`. `typing`: text goes to the field it
    /// last pointed at.
    public func actionBegan(at t: Double, points: [(x: Double, y: Double)], pids: Set<Int32>, typing: Bool = false,
                            anyFocus: Bool = false, echo: Double = FrameFence.echo) {
        lock.withLock {
            if let p = points.last { lastPoint = p }
            var spots = points.map { Spot(x: $0.x, y: $0.y) }
            if typing, let p = lastPoint { spots.append(Spot(x: p.x, y: p.y, line: true)) }
            own.removeAll { ($0.end ?? .infinity) + $0.echo < t - 5 }  // frames are processed well within 5 s
            own.append(Own(start: t, end: nil, spots: spots, pids: pids, anyFocus: anyFocus, echo: echo))
        }
    }

    /// The action returned; `inputPID`: the app it went to.
    public func actionEnded(at t: Double, inputPID pid: Int32?) {
        lock.withLock {
            guard let i = own.indices.last, own[i].end == nil else { return }
            own[i].end = t
            if let pid {
                own[i].pids.insert(pid)
                _inputPID = pid
            }
        }
    }

    private func step(_ t: Double) {
        steps.append((t, FenceStamp(frame: frameGen, focus: focusGen)))
        if steps.count > 256 { steps.removeFirst(steps.count - 256) }
    }

    private func focusStep(_ t: Double, _ why: Reason) {
        step(t)
        frameGen += 1
        focusGen += 1
        focusReason = why
    }

    // MARK: Checks

    /// The generations of a frame whose pixels were captured at `t`: a step
    /// noticed later than that may not show in them, so it is not counted.
    public func stamp(capturedAt t: Double) -> FenceStamp {
        lock.withLock { steps.first { $0.t > t }?.before ?? FenceStamp(frame: frameGen, focus: focusGen) }
    }

    public struct Verdict: Equatable, Sendable {
        public var reason: Reason?
        public var now: FenceStamp
        public var pass: Bool { reason == nil }
    }

    /// `points` of a pointer line are in pixels of a frame with `mapping`.
    public func check(_ kind: FenceClass, frame: UInt64?, focus: UInt64?, mapping: Mapping?) -> Verdict {
        lock.withLock {
            Verdict(reason: refusal(kind, frame: frame, focus: focus, mapping: mapping),
                    now: FenceStamp(frame: frameGen, focus: focusGen))
        }
    }

    private func refusal(_ kind: FenceClass, frame: UInt64?, focus: UInt64?, mapping: Mapping?) -> Reason? {
        if _mode == .off || kind == .free { return nil }
        guard let frame, let focus else { return .noGeneration }
        if focus < focusGen { return focusReason }
        if _mode == .strict, kind != .focus, frame < frameGen { return .frameChanged }
        guard case .pointer(let points) = kind, frame < frameGen else { return nil }
        guard let mapping else { return .targetChanged }
        return points.contains { changed(around: $0, since: frame, mapping) } ? .targetChanged : nil
    }

    private struct Box {
        var cols: ClosedRange<Int>, rows: ClosedRange<Int>
    }

    private func cells(around p: (x: Int, y: Int), _ m: Mapping, radius: Int = FrameFence.radius) -> Box {
        func range(_ v: Int, _ size: Int, _ n: Int) -> ClosedRange<Int> {
            let lo = min(max((v - radius) * n / size, 0), n - 1)
            return lo...max(lo, min((v + radius) * n / size, n - 1))
        }
        return Box(cols: range(p.x, m.shotW, cols), rows: range(p.y, m.shotH, rows))
    }

    /// Changes in a single column of cells do not count: that is a blinking
    /// text caret, which would refuse every click next to a focused field.
    private func changed(around p: (x: Int, y: Int), since gen: UInt64, _ m: Mapping) -> Bool {
        let b = cells(around: p, m)
        func hit(_ c: Int) -> Bool { b.rows.contains { changedIn[$0 * cols + c] > gen } }
        let changed = b.cols.filter(hit)
        guard changed.count == 1, let c = changed.first else { return !changed.isEmpty }
        // The one column may be the edge of something wider outside the box.
        return (c > 0 && hit(c - 1)) || (c + 1 < cols && hit(c + 1))
    }

    /// One log line per checked command: its verb and the numbers, never its text.
    public static func logLine(_ verb: String, frame: UInt64?, focus: UInt64?, _ v: Verdict) -> String {
        func n(_ g: UInt64?) -> String { g.map(String.init) ?? "none" }
        var line = "[FENCE \(v.pass ? "PASS" : "REJECT")] action=\(verb) cmd_gen=\(n(frame)) cur_gen=\(v.now.frame)"
            + " cmd_focus=\(n(focus)) cur_focus=\(v.now.focus)"
        if let why = v.reason { line += " reason=\(why.rawValue)" }
        return line
    }
}
