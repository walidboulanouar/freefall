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

    private final class FinishDelegate: NSObject, AVSpeechSynthesizerDelegate, @unchecked Sendable {
        private let onFinish: () -> Void
        init(_ onFinish: @escaping () -> Void) { self.onFinish = onFinish }
        func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) { onFinish() }
        func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) { onFinish() }
    }

    /// Renders `u` and returns (frames, sample rate, peak 0...1).
    static func render(_ u: AVSpeechUtterance, to path: String?) async -> (frames: Int, rate: Double, peak: Float) {
        let synth = AVSpeechSynthesizer()
        let lock = NSLock()
        var frames = 0, rate = 0.0
        var peak: Float = 0
        var file: AVAudioFile?
        var delegate: FinishDelegate?
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            var finished = false
            func complete() {
                lock.lock()
                let first = !finished
                finished = true
                lock.unlock()
                if first { done.resume() }
            }
            // macOS 27.3 fires didFinish without emitting a trailing 0-frame PCM buffer.
            let d = FinishDelegate(complete)
            delegate = d
            synth.delegate = d
            synth.write(u) { buffer in
                lock.lock()
                let already = finished
                if !already, let pcm = buffer as? AVAudioPCMBuffer, pcm.frameLength > 0 {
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
                    lock.unlock()
                    return
                }
                lock.unlock()
                if !already { complete() }  // an empty buffer marks the end on older macOS
            }
        }
        withExtendedLifetime((synth, delegate)) {}
        return lock.withLock { (frames, rate, peak) }
    }

    @Test func onDeviceVoiceRendersTheReply() async throws {
        let speech = SystemSpeech()
        #expect(speech.utterance("   ") == nil)  // a blank line is never spoken
        let u = try #require(speech.utterance("  \(Self.reply)\n"))
        #expect(u.speechString == Self.reply)
        let out = ProcessInfo.processInfo.environment["FREEFALL_REPLY_WAV"]
        let r = await Self.render(u, to: out)
        #expect(r.rate > 0)
        let seconds = Double(r.frames) / r.rate
        // Three words at normal speed: well under a second is silence or a
        // stub, several seconds a stuck voice.
        #expect(seconds > 0.4 && seconds < 5, "rendered \(seconds) s")
        #expect(r.peak > 0.05, "peak \(r.peak): the audio is not silent")
    }
}
