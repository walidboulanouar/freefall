import Foundation
import FreefallCore
import FreefallGaze

/// Both the headless check and the demo show exactly the result of this join.
enum Replay: String, CaseIterable {
    case single = "This"
    case pair = "These two"
    case previous = "Previous"
    case lost = "Tracking lost"

    var question: String {
        switch self {
        case .single: "What does this mean?"
        case .pair: "How do these two compare?"
        case .previous: "What was the previous one?"
        case .lost: "What am I looking at?"
        }
    }

    var word: Double { self == .single ? 1.05 : 1.65 }

    func run() -> [GazeTimeline.Hint] {
        let display = DisplayGeometry(id: 1, x: 0, y: 0, widthPt: 960, heightPt: 480, scale: 1)
        let map = Mapping(shotW: 960, shotH: 480, display: display)
        let timeline = GazeTimeline(display: display)
        timeline.record(seq: 11, captured: 0.90, mapping: map)
        timeline.record(seq: 12, captured: 1.50, mapping: map)
        for (t, x) in [(1.0, 0.25), (1.6, 0.75)] {
            for offset in [-0.12, -0.06, 0.0] {
                timeline.observe(CGPoint(x: x, y: 0.5), captured: t + offset, received: t + offset + 0.2)
            }
        }
        if self == .lost { timeline.observe(nil, captured: 1.63, received: 1.83) }
        let intent: GazeTimeline.Intent = self == .pair ? .pair : (self == .previous ? .previous : .this)
        return timeline.resolve(intent, at: word, now: 2.1)
    }
}
