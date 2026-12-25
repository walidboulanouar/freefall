import AVFoundation
import Foundation
import Speech

/// Hands-free's speech to text: Apple's recognizer on this Mac, fed from the
/// open microphone, reporting the words as they come. On device only
/// (`requiresOnDeviceRecognition`), so the audio never leaves the Mac; only
/// a sentence addressed to Freefall goes on to the brain, as text.
public final class StreamingSpeech: @unchecked Sendable {
    /// Why listening stopped or heard nothing, short enough for the overlay.
    public enum Problem: Error, Equatable {
        case notAllowed  // Speech Recognition denied in System Settings
        case restricted  // a profile or Screen Time blocks it
        case noOnDeviceModel  // the language has no on-device recognizer installed
        case dictationOff  // on-device recognition needs Dictation turned on
        case unavailable
        case noSpeech  // nothing said: no message
        case failed

        public var message: String? {
            switch self {
            case .notAllowed: return "Allow Speech Recognition"
            case .restricted: return "Speech recognition is restricted"
            case .noOnDeviceModel: return "Add language: Keyboard › Dictation"
            case .dictationOff: return "Turn on Dictation in System Settings"
            case .unavailable: return "Speech recognition unavailable"
            case .noSpeech: return nil
            case .failed: return "Didn't catch that"
            }
        }
    }

    public enum Heard: Equatable {
        case words(String)
        case nothing(Problem)
    }

    /// Main queue: the words so far, each time they change.
    public var onPartial: ((String) -> Void)?
    /// Main queue: recognition ended on its own (a final result or an
    /// error), with the words so far.
    public var onEnded: ((Heard) -> Void)?

    private let locale: Locale
    private let queue = DispatchQueue(label: "ai.freefall.streaming-speech")
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var latest = ""

    public init(locale: Locale) { self.locale = locale }

    public static var undecided: Bool { SFSpeechRecognizer.authorizationStatus() == .notDetermined }

    public func start() throws {
        switch SFSpeechRecognizer.authorizationStatus() {
        case .authorized: break
        case .restricted: throw Problem.restricted
        default: throw Problem.notAllowed
        }
        // Never another language, and never a server: a language this Mac
        // cannot recognize on device is an error, not a network request.
        guard let recognizer = SFSpeechRecognizer(locale: locale), recognizer.supportsOnDeviceRecognition else {
            throw Problem.noOnDeviceModel
        }
        guard recognizer.isAvailable else { throw Problem.unavailable }
        let req = SFSpeechAudioBufferRecognitionRequest()
        req.shouldReportPartialResults = true
        req.requiresOnDeviceRecognition = true
        queue.sync {
            task?.cancel()
            request = req
            latest = ""
        }
        let t = recognizer.recognitionTask(with: req) { [weak self] result, error in
            guard let self else { return }
            self.queue.async {
                guard self.request === req else { return }  // cancelled, or a newer session
                if let words = result?.bestTranscription.formattedString, !words.isEmpty, words != self.latest {
                    self.latest = words
                    if let onPartial = self.onPartial { DispatchQueue.main.async { onPartial(words) } }
                }
                if error != nil || result?.isFinal == true {
                    // The final result can come back empty after good
                    // partials (on-device recognition does this): keep them.
                    let heard = Self.outcome(words: self.latest, error: error)
                    self.request = nil
                    self.task = nil
                    if let onEnded = self.onEnded { DispatchQueue.main.async { onEnded(heard) } }
                }
            }
        }
        queue.sync { task = t }
    }

    /// One 24 kHz mono PCM16 chunk from the microphone.
    public func append(_ chunk: Data) {
        guard let buffer = AppleOnDeviceSpeech.buffer(chunk) else { return }
        queue.sync { request }?.append(buffer)
    }

    /// Ends this session; nothing more is reported from it.
    public func cancel() {
        queue.sync {
            task?.cancel()
            request = nil
            task = nil
            latest = ""
        }
    }

    /// Words win over an error that came after them; otherwise the error says
    /// what to fix.
    static func outcome(words: String, error: Error?) -> Heard {
        let text = words.trimmingCharacters(in: .whitespacesAndNewlines)
        if !text.isEmpty { return .words(text) }
        guard let error else { return .nothing(.noSpeech) }
        return .nothing(problem(for: error as NSError))
    }

    /// The recognizer errors people hit first; anything else is "Didn't
    /// catch that".
    static func problem(for e: NSError) -> Problem {
        switch (e.domain, e.code) {
        case ("kAFAssistantErrorDomain", 1101): return .dictationOff  // Siri and Dictation are disabled
        case ("kAFAssistantErrorDomain", 1110): return .noSpeech  // no speech detected
        case ("kAFAssistantErrorDomain", 203), ("kAFAssistantErrorDomain", 216),
             ("kAFAssistantErrorDomain", 301): return .noSpeech  // retry / cancelled
        default: return .failed
        }
    }
}
