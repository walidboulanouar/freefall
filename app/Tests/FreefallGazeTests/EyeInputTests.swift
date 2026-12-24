import CoreVideo
import Foundation
import Testing

@testable import FreefallGaze

struct EyeInputTests {
    @Test func syntheticEyesHaveTheExpectedShapeAndRejectInvalidCrops() throws {
        var raw: CVPixelBuffer?
        let format = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        try #require(CVPixelBufferCreate(nil, 400, 200, format, nil, &raw) == kCVReturnSuccess)
        let buffer = try #require(raw)
        CVPixelBufferLockBaseAddress(buffer, [])
        defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
        let base = try #require(CVPixelBufferGetBaseAddressOfPlane(buffer, 0)).assumingMemoryBound(to: UInt8.self)
        let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, 0)
        for y in 0..<200 {
            for x in 0..<400 { base[y * stride + x] = UInt8((x + y) % 200 + 24) }
        }
        let chroma = try #require(CVPixelBufferGetBaseAddressOfPlane(buffer, 1))
        memset(chroma, 128, CVPixelBufferGetBytesPerRowOfPlane(buffer, 1) * 100)
        let left = CGPoint(x: 132, y: 100)
        let right = CGPoint(x: 268, y: 100)
        let crop = try #require(LocalEyeModel.crop(buffer, left, right))
        #expect(crop.shape == [1, 3, 64, 256])
        #expect((0..<crop.count).allSatisfy { (-1...1).contains(crop[$0].doubleValue) })
        #expect(LocalEyeModel.crop(buffer, .zero, right) == nil)
        #expect(LocalEyeModel.crop(buffer, left, left) == nil)
        let lid = [
            CGPoint(x: 108, y: 100), CGPoint(x: 156, y: 100),
            CGPoint(x: 132, y: 94), CGPoint(x: 132, y: 106),
        ]
        let features = try #require(eyeFeatures(buffer, lid, left))
        #expect(features.count == 50 && features.allSatisfy(\.isFinite))
        #expect(eyeFeatures(buffer, Array(lid.prefix(2)), left) == nil)
        #expect(eyeFeatures(buffer, lid, .zero) == nil)
    }
}
