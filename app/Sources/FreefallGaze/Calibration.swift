import Foundation

/// Collect one robust observation per dot. Discard the transition between
/// targets and restart the current dot if the detector loses either eye.
public struct GazeSampler {
    private var start: Double
    private var rows: [[Double]] = []
    private var last = -Double.infinity
    public private(set) var samples: [[Double]] = []
    public var index: Int { samples.count }
    public init(start: Double) { self.start = start }

    public mutating func add(_ features: [Double]?, at time: Double) -> Bool {
        guard index < GazeCalibration.targets.count, time.isFinite, time > last, time - start >= 0.75 else {
            return false
        }
        if time - last > 0.25 { rows.removeAll() }
        last = time
        guard let features, !features.isEmpty, features.allSatisfy(\.isFinite),
            features.count == (samples.first ?? rows.first ?? features).count
        else {
            rows.removeAll()
            return false
        }
        rows.append(features)
        guard rows.count == 5 else { return false }
        samples.append(features.indices.map { i in rows.map { $0[i] }.sorted()[2] })
        rows.removeAll()
        start = time
        return true
    }
}

/// Small dual ridge fit. Fold the nine observations into a linear readout
/// once so inference needs only two dot products. No persistent profile.
public struct GazeCalibration {
    public static let targets = [
        CGPoint(x: 0.5, y: 0.5), CGPoint(x: 0.1, y: 0.12), CGPoint(x: 0.9, y: 0.88),
        CGPoint(x: 0.9, y: 0.12), CGPoint(x: 0.1, y: 0.88), CGPoint(x: 0.5, y: 0.12),
        CGPoint(x: 0.5, y: 0.88), CGPoint(x: 0.1, y: 0.5), CGPoint(x: 0.9, y: 0.5),
    ]
    private let mean, wx, wy: [Double]

    private static func dot(_ a: [Double], _ b: [Double]) -> Double {
        zip(a, b).reduce(0) { $0 + $1.0 * $1.1 }
    }

    public init?(samples: [[Double]]) {
        let n = Self.targets.count
        guard samples.count == n, let first = samples.first, !first.isEmpty,
            samples.allSatisfy({ $0.count == first.count && $0.allSatisfy(\.isFinite) })
        else { return nil }
        let m = first.indices.map { i in samples.reduce(0.0) { $0 + $1[i] } / Double(n) }
        let centered = samples.map { zip($0, m).map(-) }
        let variance = centered.reduce(0.0) { $0 + Self.dot($1, $1) } / Double(n)
        guard variance.isFinite, variance > 1e-8 else { return nil }
        var a: [[Double]] = []
        for (i, target) in Self.targets.enumerated() {
            var row = centered.map { Self.dot(centered[i], $0) }
            row[i] += max(1e-6, variance * 0.075)
            row += [target.x - 0.5, target.y - 0.5]
            a.append(row)
        }
        for k in 0..<n {
            let pivot = a[k][k]
            guard pivot.isFinite, pivot > 0 else { return nil }
            for j in k..<(n + 2) { a[k][j] /= pivot }
            for i in 0..<n where i != k {
                let factor = a[i][k]
                for j in k..<(n + 2) { a[i][j] -= factor * a[k][j] }
            }
        }
        func weights(_ col: Int) -> [Double] {
            first.indices.map { j in (0..<n).reduce(0.0) { $0 + centered[$1][j] * a[$1][col] } }
        }
        mean = m
        wx = weights(n)
        wy = weights(n + 1)
        // A fit that collapsed to one axis still has finite coefficients.
        // Check both spans before showing the user a stationary ring.
        for axis in [wx, wy] {
            let projected = centered.map { Self.dot($0, axis) }
            guard projected.allSatisfy(\.isFinite), let low = projected.min(), let high = projected.max(),
                high - low > 0.2
            else { return nil }
        }
    }

    public func predict(_ features: [Double]) -> CGPoint? {
        guard features.count == mean.count else { return nil }
        let delta = zip(features, mean).map(-)
        let x = 0.5 + Self.dot(delta, wx)
        let y = 0.5 + Self.dot(delta, wy)
        guard (0..<1).contains(x), (0..<1).contains(y) else { return nil }
        return CGPoint(x: x, y: y)
    }
}
