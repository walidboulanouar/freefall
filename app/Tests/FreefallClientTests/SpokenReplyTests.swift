import AVFoundation
import Foundation
import Testing
@testable import FreefallClient

/// Spoken replies: the on-device voice renders real audio for a `say` line.
/// Rendered to buffers with AVSpeechSynthesizer.write, never played.
/// FREEFALL_REPLY_WAV=<path> also writes the audio to a WAV there, so a
/// speech-to-text check can compare it with the reply text (README: Voice that stays on your Mac).
@Suite struct SpokenReplyTests {
    static let reply = "I typed hello"

    /// macOS may deliver didFinish without a zero-length buffer. Serialize
    /// callbacks, and bound the test independently of either completion signal.
    private final class Render: NSObject, AVSpeechSynthesizerDelegate, @unchecked Sendable {
        let lock = NSLock()
        let path: String?
        var frames = 0, rate = 0.0
        var peak: Float = 0
        var file: AVAudioFile?
        var finished = false
        var cancelled = false

        init(path: String?) { self.path = path }

        func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
            lock.withLock { finished = true }
        }

        func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
            lock.withLock { cancelled = true }
        }

        func insert(_ buffer: AVAudioBuffer) {
            lock.withLock {
                guard let pcm = buffer as? AVAudioPCMBuffer else { return }
                guard pcm.frameLength > 0 else { finished = true; return }
                frames += Int(pcm.frameLength)
                rate = pcm.format.sampleRate
                if let ch = pcm.floatChannelData?[0] {
                    for i in 0..<Int(pcm.frameLength) { peak = max(peak, abs(ch[i])) }
                } else if let ch = pcm.int16ChannelData?[0] {
                    for i in 0..<Int(pcm.frameLength) { peak = max(peak, abs(Float(ch[i]) / 32768)) }
                }
                if let path {
                    if file == nil {
                        file = try? AVAudioFile(forWriting: URL(fileURLWithPath: path), settings: pcm.format.settings,
                                                commonFormat: pcm.format.commonFormat, interleaved: pcm.format.isInterleaved)
                    }
                    try? file?.write(from: pcm)
                }
            }
        }

        func result() -> (frames: Int, rate: Double, peak: Float, finished: Bool, cancelled: Bool) {
            lock.withLock { (frames, rate, peak, finished, cancelled) }
        }
    }

    @MainActor static func render(_ u: AVSpeechUtterance, to path: String?) async throws -> (frames: Int, rate: Double, peak: Float) {
        let synth = AVSpeechSynthesizer()
        let output = Render(path: path)
        synth.delegate = output
        synth.write(u) { output.insert($0) }
        defer { synth.stopSpeaking(at: .immediate) }
        return try await finished(output, within: .seconds(8))
    }

    /// The rendered reply, or why there is none. Never waits past `limit`.
    @MainActor private static func finished(_ output: Render, within limit: Duration) async throws
        -> (frames: Int, rate: Double, peak: Float) {
        let clock = ContinuousClock()
        let deadline = clock.now.advanced(by: limit)
        repeat {
            let r = output.result()
            if r.finished && r.frames > 0 && !r.cancelled { return (r.frames, r.rate, r.peak) }
            if r.cancelled { throw RenderFailure.cancelled }
            try await Task.sleep(for: .milliseconds(20))
        } while clock.now < deadline
        throw RenderFailure.timedOut
    }

    private enum RenderFailure: Error { case cancelled, timedOut }

    /// One second of silence, as the synthesizer would hand it over.
    private static func second() throws -> AVAudioPCMBuffer {
        let format = try #require(AVAudioFormat(standardFormatWithSampleRate: 22050, channels: 1))
        let pcm = try #require(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 22050))
        pcm.frameLength = 22050
        return pcm
    }

    /// No speech here: the callbacks are called by hand.
    @MainActor @Test func aRenderEndsHoweverTheSynthesizerReportsIt() async throws {
        let synth = AVSpeechSynthesizer(), said = AVSpeechUtterance(string: Self.reply)
        // `didFinish` alone (macOS 27.3) and an empty buffer alone both end it.
        let told = Render(path: nil)
        told.insert(try Self.second())
        told.speechSynthesizer(synth, didFinish: said)
        #expect(try await Self.finished(told, within: .seconds(5)).frames == 22050)
        let emptied = Render(path: nil), end = try Self.second()
        end.frameLength = 0
        emptied.insert(try Self.second())
        emptied.insert(end)
        #expect(try await Self.finished(emptied, within: .seconds(5)).frames == 22050)
        // Cancelled: an error at once, even with audio already in.
        let cancelled = Render(path: nil)
        cancelled.insert(try Self.second())
        cancelled.speechSynthesizer(synth, didCancel: said)
        await #expect(throws: RenderFailure.cancelled) { try await Self.finished(cancelled, within: .seconds(5)) }
        // Neither signal: the limit ends it.
        let silent = Render(path: nil)
        silent.insert(try Self.second())
        await #expect(throws: RenderFailure.timedOut) { try await Self.finished(silent, within: .milliseconds(60)) }
        // The test's own task cancelled: it ends too.
        let waiting = Task { @MainActor in try await Self.finished(Render(path: nil), within: .seconds(5)) }
        waiting.cancel()
        await #expect(throws: CancellationError.self) { try await waiting.value }
    }

    @MainActor @Test func onDeviceVoiceRendersTheReply() async throws {
        let speech = SystemSpeech()
        #expect(speech.utterance("   ") == nil)  // a blank line is never spoken
        let u = try #require(speech.utterance("  \(Self.reply)\n"))
        #expect(u.speechString == Self.reply)
        let out = ProcessInfo.processInfo.environment["FREEFALL_REPLY_WAV"]
        let r = try await Self.render(u, to: out)
        #expect(r.rate > 0)
        let seconds = Double(r.frames) / r.rate
        // Three words at normal speed: well under a second is silence or a
        // stub, several seconds a stuck voice.
        #expect(seconds > 0.4 && seconds < 5, "rendered \(seconds) s")
        #expect(r.peak > 0.05, "peak \(r.peak): the audio is not silent")
    }
}
