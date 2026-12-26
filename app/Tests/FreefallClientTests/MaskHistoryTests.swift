import CoreGraphics
import CoreVideo
import Foundation
import Testing
@testable import FreefallClient
@testable import FreefallCore

/// Account for changes applied after the raw pixel grid is sampled.
struct MaskHistoryTests {
    @Test func aMaskOnlyChangeInvalidatesJustTheAffectedHeartbeat() throws {
        var frames: [CapturedFrame] = []
        let c = ScreenCapturer(options: CaptureOptions(), clock: SessionClock()) { frames.append($0) }
        c.secureFields = { _ in .mask([]) }
        let pb = try SecureFieldMaskTests.white()
        func heartbeat(_ vaults: [CGRect]) {
            c.passwordManagerWindows = { vaults }
            c.emit(pb, width: 160, height: 120, changed: [], area: SecureFieldMaskTests.area)
        }
        let vault = PasswordManagerMaskTests.vault
        heartbeat([])
        heartbeat([vault])
        heartbeat([vault]) // previous + current covers the same pixels twice
        heartbeat([])      // the previous window is still covered for one frame
        heartbeat([])
        heartbeat([])
        try #require(frames.count == 6)
        #expect(MaskTests.luma(frames[1].jpeg).px[20 * 160 + 60] < 10)
        #expect(MaskTests.luma(frames[4].jpeg).px[20 * 160 + 60] > 240)
        let covered = [38, 8, 44, 28]  // includes the 2 px margin
        #expect(frames.map { $0.changedRect } == [[], covered, [], [], covered, []])
    }

    @Test func movingAPrivateWindowInvalidatesHistoryOnlyAfterASend() throws {
        let (c, box) = try DisplayMoveTests().capturer()
        c.passwordManagerWindows = { [] }
        let pb = try SecureFieldMaskTests.white()
        func heartbeat() { c.emit(pb, width: 160, height: 120, changed: [], area: c.display) }
        heartbeat()
        box.windows = []
        heartbeat()
        #expect(box.frames.count == 1)
        box.windows = [(-200, 50, 30, 30)]
        heartbeat()
        heartbeat()
        try #require(box.frames.count == 3)
        #expect(box.frames[1].changedRect == [20, 20, 120, 60])
        #expect(box.frames[2].changedRect == [])
    }

    @Test func changesOnAnotherDisplayLeaveThePictureAndItsHistoryAlone() throws {
        let fixture = HeartbeatReuseTests()
        for privateMode in [false, true] {
            let (c, box) = try fixture.primed(privateMode: privateMode)
            for x in [10.0, 45.0] {
                box.vaults = [CGRect(x: x, y: 50, width: 10, height: 20)]
                box.windows = [DisplayMoveTests.onFirst, (x, 50, 20, 20)]
                try fixture.heartbeat(c)
                let frame = try #require(box.frames.last)
                #expect(frame.changedRect == [])
                #expect(frame.jpeg == HeartbeatReuseTests.marker)
                #expect(frame.windows == (privateMode ? 1 : nil))
            }
            #expect(box.frames.count == 3)
        }
    }

    @Test func privateModeOnlyTracksHiddenPixelsInsideTheSharedWindows() throws {
        let fixture = HeartbeatReuseTests()
        let (c, box) = try fixture.primed(privateMode: true)  // shown x: 20..<100, y: 20..<80
        box.vaults = [CGRect(x: -177, y: 58, width: 10, height: 10)]
        try fixture.heartbeat(c)
        let outside = try #require(box.frames.last)
        #expect(outside.changedRect == [])
        #expect(outside.jpeg == HeartbeatReuseTests.marker)
        // The left side now overlaps the shared window.
        box.vaults = [CGRect(x: -198, y: 58, width: 20, height: 10)]
        try fixture.heartbeat(c)
        let inside = try #require(box.frames.last)
        #expect(inside.changedRect == [82, 34, 18, 24])
        try #require(inside.jpeg != HeartbeatReuseTests.marker)
        let px = MaskTests.luma(inside.jpeg).px
        #expect(px[44 * 160 + 70] > 240 && px[44 * 160 + 92] < 10 && px[44 * 160 + 116] < 10)
    }

    @Test func shrinkingTheFrameInvalidatesOldTargetsOutsideTheNewSize() throws {
        let fixture = HeartbeatReuseTests()
        let (c, box) = try fixture.capturer()
        for width in [320, 160, 160] {
            let layout = ScreenCapturer.FrameLayout(width: width, height: 120, area: SecureFieldMaskTests.area,
                                                    hidden: [], shown: nil)
            c.send(Data(), layout: layout, changed: [], windows: nil)
        }
        try #require(box.frames.count == 3)
        #expect(box.frames[1].meta.changed_rect == nil)
        #expect(box.frames[2].changedRect == [])
        var history = FrameHistory()
        for frame in box.frames { history.record(seq: frame.seq, ts: 0, changedRect: frame.changedRect) }
        #expect(history.isStale(seq: box.frames[0].seq, now: 2, point: (300, 60)))
    }

    @Test func clipFieldsAfterRoundingAndPaddingAtTheEdgeOfTheFrame() throws {
        let fixture = HeartbeatReuseTests()
        let (c, box) = try fixture.capturer()
        for field in [CGRect(x: -250, y: 45.25, width: 16, height: 10),
                      CGRect(x: -253, y: 45.25, width: 19, height: 10),
                      CGRect(x: -250, y: 45.25, width: 9.5, height: 10)] {
            box.verdict = .mask([field])
            try fixture.heartbeat(c)
        }
        try #require(box.frames.count == 3)
        #expect(box.frames[1].changedRect == [])  // only the part outside the frame moved
        #expect(box.frames[2].changedRect == [0, 8, 14, 25])
        #expect(MaskTests.luma(box.frames[2].jpeg).px[20 * 160] < 20)  // one pixel of margin remains
        box.verdict = .mask([])
        try fixture.heartbeat(c)
        #expect(box.frames.last?.changedRect == [0, 8, 1, 25])
    }

    @Test func aMovingFieldBlocksBothLocationsButNotADistantClick() throws {
        let fixture = HeartbeatReuseTests()
        let (c, box) = try fixture.capturer()
        let fixed = CGRect(x: -170, y: 89, width: 6, height: 7)
        let field = CGRect(x: -235, y: 45, width: 6, height: 6)
        box.verdict = .mask([field, fixed])
        try fixture.heartbeat(c)
        box.verdict = .mask([fixed, field.offsetBy(dx: 30, dy: 5)])
        try fixture.heartbeat(c)
        try #require(box.frames.count == 2)
        let after = box.frames[1]
        #expect(after.changedRect == [8, 8, 76, 26])
        let px = MaskTests.luma(after.jpeg).px
        #expect(px[16 * 160 + 16] > 240 && px[26 * 160 + 76] < 10)
        var history = FrameHistory()
        history.record(seq: box.frames[0].seq, ts: 0, changedRect: nil)
        history.record(seq: after.seq, ts: 1, changedRect: after.changedRect)
        for point in [(16, 16), (76, 26)] {
            #expect(history.isStale(seq: box.frames[0].seq, now: 2, point: point))
        }
        #expect(!history.isStale(seq: box.frames[0].seq, now: 2, point: (150, 100)))
    }

    @Test func aChangedMaskCannotNarrowAnUnrelatedRawChangeOrUnknownRegion() throws {
        let fixture = HeartbeatReuseTests()
        let (c, box) = try fixture.capturer()
        let pb = try SecureFieldMaskTests.white()
        try fixture.heartbeat(c, pb)
        box.verdict = .mask([HeartbeatReuseTests.vault])
        c.emit(pb, width: 160, height: 120, changed: [100, 50, 8, 4], area: SecureFieldMaskTests.area)
        box.verdict = .mask([])
        c.emit(pb, width: 160, height: 120, changed: nil, area: SecureFieldMaskTests.area)
        try fixture.heartbeat(c, pb, area: DisplayMoveTests.second)
        try #require(box.frames.count == 4)
        #expect(box.frames[1].changedRect == [38, 8, 70, 46])
        #expect(box.frames[2].changedRect == nil)
        #expect(box.frames[3].changedRect == [0, 0, 160, 120])
    }

    @Test func aHeldGridChangeTakesPrecedenceOverASmallMask() throws {
        let fixture = HeartbeatReuseTests()
        let (c, box) = try fixture.capturer()
        c.display = SecureFieldMaskTests.area
        let pb = try SecureFieldMaskTests.white()
        c.process(pb, status: nil, displayTime: nil, captured: nil)
        box.verdict = .hold(.noAccess)
        CVPixelBufferLockBaseAddress(pb, [])
        memset(CVPixelBufferGetBaseAddress(pb), 0, CVPixelBufferGetBytesPerRow(pb) * 120)
        CVPixelBufferUnlockBaseAddress(pb, [])
        c.process(pb, status: nil, displayTime: nil, captured: nil)
        #expect(box.frames.count == 1)
        box.verdict = .mask([HeartbeatReuseTests.vault])
        try fixture.heartbeat(c, pb)
        try fixture.heartbeat(c, pb)
        try #require(box.frames.count == 3)
        #expect(box.frames[1].changedRect == [0, 0, 160, 120])
        #expect(box.frames[2].changedRect == [])
    }
}
