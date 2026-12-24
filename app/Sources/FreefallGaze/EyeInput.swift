import CoreML
import CoreVideo
import Foundation

// Both encoders read the locked camera buffer. No frame survives the call.
func eyeFeatures(_ image: CVPixelBuffer, _ points: [CGPoint], _ pupil: CGPoint?) -> [Double]? {
    guard points.count >= 4, let raw = CVPixelBufferGetBaseAddressOfPlane(image, 0) else {
        return nil
    }
    let w = CVPixelBufferGetWidthOfPlane(image, 0)
    let h = CVPixelBufferGetHeightOfPlane(image, 0)
    let stride = CVPixelBufferGetBytesPerRowOfPlane(image, 0)
    guard points.allSatisfy({ (0..<Double(w)).contains($0.x) && (0..<Double(h)).contains($0.y) })
    else { return nil }
    guard let a = points.min(by: { $0.x < $1.x }), let z = points.max(by: { $0.x < $1.x }) else {
        return nil
    }
    let dx = z.x - a.x
    let dy = z.y - a.y
    let width = hypot(dx, dy)
    guard width.isFinite, width > 15 else { return nil }
    let mid = CGPoint(x: (a.x + z.x) / 2, y: (a.y + z.y) / 2)
    func u(_ p: CGPoint) -> Double { ((p.x - mid.x) * dx + (p.y - mid.y) * dy) / (width * width) }
    func v(_ p: CGPoint) -> Double { ((p.y - mid.y) * dx - (p.x - mid.x) * dy) / (width * width) }
    let ys = points.map(v)
    let opening = (ys.max() ?? 0) - (ys.min() ?? 0)
    guard opening > 0.095 else { return nil }
    // Sample a small, roll-corrected patch from the luma plane. Nothing is written to disk.
    let bytes = raw.assumingMemoryBound(to: UInt8.self)
    var patch = [Double]()
    for j in 0..<5 {
        for i in 0..<9 {
            let x = Double(i - 4) * 0.095
            let y = Double(j - 2) * 0.082
            var sum = 0.0
            for sy in [-0.021, 0.021] {
                for sx in [-0.023, 0.023] {
                    let ix = Int((mid.x + (x + sx) * dx - (y + sy) * dy).rounded())
                    let iy = Int((mid.y + (x + sx) * dy + (y + sy) * dx).rounded())
                    guard (0..<w).contains(ix), (0..<h).contains(iy) else { return nil }
                    sum += Double(bytes[iy * stride + ix])
                }
            }
            patch.append(sum / 4)
        }
    }
    let mean = patch.reduce(0, +) / Double(patch.count)
    let sd = sqrt(patch.reduce(0) { $0 + ($1 - mean) * ($1 - mean) } / Double(patch.count))
    guard sd > 5, mean > 20 else { return nil }
    let norm = patch.map { ($0 - mean) / max(sd, 12) }
    var mass = 0.0
    var cx = 0.0
    var cy = 0.0
    for (i, value) in norm.enumerated() {
        let m = pow(max(0, -value), 2)
        mass += m
        cx += m * Double(i % 9 - 4) * 0.095
        cy += m * Double(i / 9 - 2) * 0.082
    }
    guard mass > 0.01 else { return nil }
    let px = pupil.map(u) ?? cx / mass
    let py = pupil.map(v) ?? cy / mass
    guard abs(px) < 0.45 && abs(py) < 0.35 else { return nil }
    return [px * 16, py * 23, cx / mass * 7, cy / mass * 13, opening * 3] + norm.map { $0 * 0.16 }
}

/// Optional, user-supplied Core ML encoder. The default path uses the two
/// luma patches above. Never mix encoders within a calibration.
public final class LocalEyeModel {
    private let model: MLModel
    public init(compiledModel: URL) throws {
        let config = MLModelConfiguration()
        config.computeUnits = .cpuOnly
        model = try MLModel(contentsOf: compiledModel, configuration: config)
        guard model.modelDescription.inputDescriptionsByName["eyes"]?.multiArrayConstraint?.shape == [1, 3, 64, 256],
            model.modelDescription.outputDescriptionsByName["direction"]?.type == .multiArray
        else { throw CocoaError(.fileReadCorruptFile) }
    }

    func features(_ image: CVPixelBuffer, left: CGPoint, right: CGPoint) -> [Double]? {
        guard let eyes = Self.crop(image, left, right),
            let input = try? MLDictionaryFeatureProvider(dictionary: [
                "eyes": MLFeatureValue(multiArray: eyes)
            ]),
            let prediction = try? model.prediction(from: input),
            let v = prediction.featureValue(for: "direction")?.multiArrayValue, v.count == 9
        else { return nil }
        let values = (0..<9).map { v[$0].doubleValue }
        guard values.allSatisfy(\.isFinite) else { return nil }
        return [values[0], values[1]] + values[3..<9].map { $0 * 0.12 }
    }

    private static func transform(_ a: CGPoint, _ b: CGPoint) -> (Double, Double, Double, Double)? {
        let left = a.x < b.x ? a : b
        let right = a.x < b.x ? b : a
        let dx = (right.x - left.x) / 136
        let dy = (right.y - left.y) / 136
        let mx = (a.x + b.x) / 2
        let my = (a.y + b.y) / 2
        guard dx > 0.25, dx < 4, abs(dy) < dx, mx.isFinite, my.isFinite else { return nil }
        return (Double(dx), Double(dy), Double(mx), Double(my))
    }

    /// The buffer is locked by the caller. Equalize luminance before restoring chroma.
    static func crop(_ image: CVPixelBuffer, _ a: CGPoint, _ b: CGPoint) -> MLMultiArray? {
        guard CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            let rawY = CVPixelBufferGetBaseAddressOfPlane(image, 0),
            let rawUV = CVPixelBufferGetBaseAddressOfPlane(image, 1)
        else { return nil }
        let w = CVPixelBufferGetWidth(image)
        let h = CVPixelBufferGetHeight(image)
        guard w >= 2, h >= 2, w % 2 == 0, h % 2 == 0 else { return nil }
        let yBytes = rawY.assumingMemoryBound(to: UInt8.self)
        let uv = rawUV.assumingMemoryBound(to: UInt8.self)
        let sy = CVPixelBufferGetBytesPerRowOfPlane(image, 0)
        let sc = CVPixelBufferGetBytesPerRowOfPlane(image, 1)
        guard let (dx, dy, mx, my) = transform(a, b),
            let out = try? MLMultiArray(shape: [1, 3, 64, 256], dataType: .float32)
        else { return nil }
        let n = 256 * 64
        let ptr = out.dataPointer.assumingMemoryBound(to: Float.self)
        var histogram = [Int](repeating: 0, count: 256)
        for j in 0..<64 {
            let v = Double(j - 32)
            for i in 0..<256 {
                let u = Double(i - 128)
                let x = mx + u * dx - v * dy
                let y = my + u * dy + v * dx
                guard x >= 0, y >= 0, x < Double(w - 1), y < Double(h - 1) else { return nil }
                let ix = Int(x)
                let iy = Int(y)
                let k = j * 256 + i
                let l = iy * sy + ix
                let c = (iy / 2) * sc + (ix / 2) * 2
                let ax = x - Double(ix)
                let ay = y - Double(iy)
                let top = Double(yBytes[l]) * (1 - ax) + Double(yBytes[l + 1]) * ax
                let bottom = Double(yBytes[l + sy]) * (1 - ax) + Double(yBytes[l + sy + 1]) * ax
                let lum = Int((top * (1 - ay) + bottom * ay).rounded())
                histogram[lum] += 1
                ptr[k] = Float(lum)
                ptr[n + k] = (Float(uv[c]) - 128) * 255 / 224
                ptr[2 * n + k] = (Float(uv[c + 1]) - 128) * 255 / 224
            }
        }
        guard let first = histogram.first(where: { $0 > 0 }), first < n else { return nil }
        var total = 0
        let lut = histogram.map { count -> Float in
            total += count
            return Float(total - first) * 255 / Float(n - first)
        }
        func norm(_ channel: Float) -> Float { min(1, max(-1, channel * (2 / 255) - 1)) }
        for k in 0..<n {
            let y = lut[Int(ptr[k])]
            let cb = ptr[n + k]
            let cr = ptr[2 * n + k]
            ptr[k] = norm(y + 1.402 * cr)
            ptr[n + k] = norm(y - 0.344136 * cb - 0.714136 * cr)
            ptr[2 * n + k] = norm(y + 1.772 * cb)
        }
        return out
    }
}
