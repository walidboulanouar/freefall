import AppKit
import AVFoundation
import FreefallClient
import FreefallCore
import Speech

/// MicStreamer produces 40 ms PCM16 chunks at 24 kHz. Keep a short lead-in
/// locally so a quiet initial consonant survives the speech threshold.
struct VoiceClip {
    private(set) var chunks: [Data] = []
    private var voiced = 0
    private var quiet = 0
    var started: Bool { voiced >= 2 }
    // A stable short command can finish sooner. Keep the longer pause
    // for dictation, conjunctions and a recognizer still catching up.
    var complete: Bool { started && quiet >= 14 }
    func ready(_ partial: String) -> Bool {
        guard started, !partial.isEmpty else { return false }
        if complete { return true }
        guard quiet >= 11 else { return false }
        let words = partial.lowercased().split { !$0.isLetter && !$0.isNumber }
        guard (2...7).contains(words.count), let first = words.first, let last = words.last else { return false }
        if words.contains(where: { ["and", "then", "or", "but", "with", "that"].contains($0) }) { return false }
        if ["a", "an", "the", "my", "to", "on", "in", "at", "for", "of", "from"].contains(last) { return false }
        return ["open", "launch", "click", "show", "scroll"].contains(first) ||
            (first == "new" && ["tab", "window"].contains(last))
    }
    var endedWithoutPartial: Bool { started && quiet >= 24 }
    var tooLong: Bool { chunks.count >= 750 }

    mutating func append(_ data: Data) {
        let level = data.withUnsafeBytes { AudioLevel.rms(Array($0.bindMemory(to: Int16.self))) }
        chunks.append(data)
        if level > 0.004 {
            voiced += 1
            quiet = 0
        } else {
            quiet += 1
            if !started && quiet > 3 { voiced = 0 }
        }
        if !started && chunks.count > 8 { chunks.removeFirst() }
    }
}

final class HandsFree: NSObject {
    private unowned let app: AppState
    private let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 158, height: 36),
                                styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let start = NSButton()
    private let toggle = NSButton()
    private let status = NSTextField(labelWithString: "")
    private var timer: Timer?
    private var enabled: Bool {
        get { app.defaults.bool(forKey: "handsFreeWake") }
        set { app.defaults.set(newValue, forKey: "handsFreeWake") }
    }
    private var now: Double { ProcessInfo.processInfo.systemUptime }
    private var clip = VoiceClip()
    private var until = 0.0
    private var waiting = 0.0
    var awaitingTask: Bool { waiting > 0 }
    private(set) var answerTo: String?
    private var taskID: String?
    private var superseded: String?
    // A text-only question must never open the microphone.
    private var voiceWindow: Double { app.conversationActive ? now + 12 : 0 }
    private var lastCommandError: String?
    private var quietUntil = 0.0
    private var blocked = false
    private var asking = false
    private var generation = 0
    private var mic: MicStreamer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var recognition: SFSpeechRecognitionTask?
    private var recognizer: SFSpeechRecognizer?
    private var began = 0.0
    private var partial: Double?
    private var finishing = false
    private var lastAudio = 0.0
    private var partialText = ""
    private var errorUntil = 0.0
    private var questionPanel: VoiceQuestion?
    private(set) var question: String?
    private var lastReply: String?
    private var literalRequest: String?
    private var literalID: String?
    private var focusMessage: String?
    private var previousFolder: URL?
    // Push-to-talk can continue a desktop task without permission to keep listening.
    private var keyboardTurn = false
    private var contextExpires = 0.0

    private func expireContext() {
        if contextExpires > 0 && now >= contextExpires {
            previousFolder = nil
            app.session?.chromeFollowUp = false
            contextExpires = 0
        }
    }
    private var choices: [URL] = []

    init(_ app: AppState, showPanel: Bool = true) {
        self.app = app
        super.init()
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hidesOnDeactivate = false
        let pill = NSVisualEffectView(frame: panel.contentRect(forFrameRect: panel.frame))
        pill.material = .popover
        pill.state = .active
        pill.wantsLayer = true
        pill.layer?.cornerRadius = 18
        pill.layer?.masksToBounds = true
        panel.contentView = pill
        start.image = NSApp.applicationIconImage
        start.imageScaling = .scaleProportionallyUpOrDown
        start.frame = NSRect(x: 3, y: 1, width: 34, height: 34)
        start.action = #selector(converse)
        toggle.frame = NSRect(x: 122, y: 1, width: 33, height: 34)
        toggle.action = #selector(change)
        for button in [start, toggle] {
            button.isBordered = false
            button.target = self
            pill.addSubview(button)
        }
        status.frame = NSRect(x: 37, y: 10, width: 85, height: 17)
        status.font = .systemFont(ofSize: 12, weight: .medium)
        status.alignment = .center
        pill.addSubview(status)
        guard showPanel else { return }
        questionPanel = VoiceQuestion()
        questionPanel?.onDismiss = { [weak self] in self?.end() }
        tick()
        panel.orderFrontRegardless()
        timer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in self?.tick() }
    }

    static func origin(frame: CGRect, visible: CGRect, inset: CGFloat, size: CGSize) -> CGPoint {
        CGPoint(x: frame.midX - size.width / 2, y: min(visible.maxY, frame.maxY - inset) - size.height - 6)
    }

    private func render(_ label: String) {
        if let screen = NSScreen.main ?? NSScreen.screens.first {
            let p = Self.origin(frame: screen.frame, visible: screen.visibleFrame,
                                inset: screen.safeAreaInsets.top, size: panel.frame.size)
            if panel.frame.origin != p {
                panel.setFrameOrigin(p)
                if let question { questionPanel?.present(question, below: panel.frame, colors: app.overlay.model.replyColors) }
            }
        }
        let active = app.conversationActive || app.current != nil || app.live || app.listening || waiting > 0
        let pause = enabled || active || asking
        let title = active ? "Stop Freefall" : "Start a voice conversation"
        start.toolTip = title
        start.setAccessibilityLabel(title)
        let action = pause ? "Pause hands-free listening" : "Start a conversation and enable local Hey Freefall listening"
        toggle.toolTip = action
        toggle.setAccessibilityLabel(action)
        toggle.image = NSImage(systemSymbolName: pause ? "pause.fill" : "mic", accessibilityDescription: action)
        status.stringValue = label
        status.textColor = mic != nil || app.listening || app.live ? .systemOrange : .labelColor
    }

    @objc private func change() {
        if enabled || asking || app.conversationActive || app.current != nil || waiting > 0 || app.live || app.listening {
            app.stop()
            tick()
        } else { authorize(wake: true) }
    }

    @objc private func converse() { app.toggleConversation() }

    func toggleSession() {
        if asking { pause() }
        else { authorize(wake: false) }
    }

    func pause() {
        enabled = false
        asking = false
        end()
    }

    // Consent for one conversation does not imply consent for continuous
    // listening. Remember the explanation separately from the pause switch.
    static func needsExplanation(wake: Bool, defaults: UserDefaults) -> Bool {
        !defaults.bool(forKey: wake ? "handsFreeWakeConsent" : "handsFreeConsent")
    }

    private func authorize(wake: Bool) {
        guard !asking, !app.live, !app.listening else { return }
        guard app.disclosureAccepted else { app.showDisclosure(); return }
        let alert = NSAlert()
        alert.messageText = wake ? "Listen now, then wait for “Hey Freefall” between conversations?" : "Start a voice conversation?"
        alert.informativeText = "Wake listening stays on this Mac. During a conversation, requests use the same audio and provider settings as push to talk. Nearby voices can be mistaken for you. Pause with the right button."
        alert.addButton(withTitle: "Allow")
        alert.addButton(withTitle: "Cancel")
        let needsAudioConsent = !app.voiceStaysLocal && !app.defaults.bool(forKey: "handsFreeProviderAudio")
        if (needsAudioConsent || Self.needsExplanation(wake: wake, defaults: app.defaults)) &&
            alert.runModal() != .alertFirstButtonReturn { return }
        if needsAudioConsent { app.defaults.set(true, forKey: "handsFreeProviderAudio") }
        asking = true
        Task { @MainActor in
            let allowed: Bool
            switch MicStreamer.permission {
            case .authorized: allowed = true
            case .notDetermined: allowed = await AVCaptureDevice.requestAccess(for: .audio)
            default: allowed = false
            }
            guard asking else { return }
            let speech = allowed ? await AppleOnDeviceSpeech().authorize() : false
            guard asking else { return }
            asking = false
            app.recordStatus()
            guard speech else {
                fail()
                NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_" +
                    (allowed ? "SpeechRecognition" : "Microphone"))!)
                return
            }
            app.defaults.set(true, forKey: "handsFreeConsent")
            blocked = false
            if wake {
                app.defaults.set(true, forKey: "handsFreeWakeConsent")
                enabled = true
            }
            beginConversation()
            tick()
        }
    }

    func beginConversation() {
        expireContext()
        app.conversationActive = true
        closeMic()
        errorUntil = 0
        lastCommandError = nil
        until = question == nil ? now + 12 : .infinity
    }

    func shutdown() { timer?.invalidate(); asking = false; end() }

    func end() {
        keyboardTurn = false
        contextExpires = 0
        app.session?.chromeFollowUp = false
        app.conversationActive = false
        closeMic()
        clearQuestion()
        superseded = nil
        previousFolder = nil
        app.session?.voiceFolders = nil
        waiting = 0
        taskID = nil
        lastCommandError = nil
        until = 0
        quietUntil = now + 0.8
    }

    private func clearQuestion() {
        questionPanel?.orderOut(nil)
        question = nil
        answerTo = nil
        lastReply = nil
        literalRequest = nil
        literalID = nil
        focusMessage = nil
        choices = []
    }

    func unclearFocus(_ summary: String) -> Bool {
        guard waiting > 0 else { return false }
        focusMessage = summary
        return true
    }

    private func ask(_ text: String) {
        closeMic()
        app.session?.voiceFolders = nil
        taskID = nil
        waiting = 0
        until = app.conversationActive ? .infinity : 0
        lastCommandError = nil
        quietUntil = now + 0.4
        question = text
        questionPanel?.present(text, below: panel.frame, colors: app.overlay.model.replyColors)
    }

    func suspendForInput() {
        closeMic()
        if let old = taskID {
            superseded = old
            taskID = nil
            waiting = 0
        }
    }

    private func prepareTurn(selection: URL? = nil, keyboard: Bool = false) {
        expireContext()
        keyboardTurn = keyboard
        closeMic()
        app.session?.voiceFolders = VoiceFolders(previous: previousFolder, selection: selection)
        until = 0
        waiting = now + 45
        taskID = nil
        lastCommandError = nil
        render("Working")
    }

    func pushEnded() -> String? {
        if enabled && !blocked { app.conversationActive = true }
        let retry = question == nil ? nil : literalID
        prepareTurn(keyboard: true)
        return retry
    }

    func typed(_ text: String, session: ClientSession) {
        suspendForInput()
        let words = text.lowercased().trimmingCharacters(in: .punctuationCharacters)
        if question != nil && ["dismiss", "cancel", "stop listening"].contains(words) {
            pause()
            return
        }
        let selected = choice(words)
        let retry = ["retry", "try again"].contains(words) ? literalRequest : nil
        prepareTurn(selection: selected)
        if let retry { session.retrySpoken(retry) }
        else { session.sendText(selected.map { "Open " + $0.lastPathComponent } ?? text) }
    }

    private func choice(_ words: String) -> URL? {
        let number = words.replacingOccurrences(of: "number ", with: "")
        let labels = ["one", "two", "three", "four", "five", "six"]
        let ordinal = ["first", "second", "third", "fourth", "fifth", "sixth"]
        guard question != nil, let i = choices.indices.first(where: { index in
            number == String(index + 1) || (index < labels.count &&
                (number == labels[index] || number == ordinal[index]))
        }) else { return nil }
        return choices[i]
    }

    func update(_ task: TaskUpdated) {
        if task.task_id == superseded { return }
        guard waiting > 0, taskID == nil || taskID == task.task_id else { return }
        if task.state == "done", task.reply_colors != nil {
            waiting = 0
            taskID = nil
            app.session?.voiceFolders = nil
            if let question { ask(question) } else { until = voiceWindow }
            return
        }
        if task.state == "active", question != nil { clearQuestion() }
        if task.dictation == true && task.startedByUser {
            literalRequest = task.title
            literalID = task.task_id
        }
        if task.state == "stopped" {
            taskError(lastCommandError ?? task.notes?.last ?? "Task stopped. Check History for details.")
            return
        }
        taskID = task.task_id
        waiting = now + 120
        if task.state == "done" {
            app.session?.voiceFolders = nil
            if task.needs_input == true {
                answerTo = task.startedByUser && task.dictation != true ? task.task_id : nil
                ask(lastReply ?? task.notes?.last ?? "What should I do next?")
                return
            }
            if let lastCommandError {
                taskError(lastCommandError)
                return
            }
            clearQuestion()
            waiting = 0
            taskID = nil
            until = voiceWindow
            reply()
        }
    }

    func commandFinished(_ out: ExecOutcome) {
        guard waiting > 0 else { return }
        if out.ok, out.via == "workspace" {
            let continuing = app.conversationActive || keyboardTurn
            app.session?.chromeFollowUp = continuing && out.openedChrome
            previousFolder = continuing ? out.openedFolder : nil
            contextExpires = keyboardTurn && !app.conversationActive ? now + 90 : 0
        }
        if !out.folderChoices.isEmpty { choices = out.folderChoices }
        lastCommandError = out.ok ? nil : out.error ?? "Desktop action failed. Check History."
    }

    func taskError(_ message: String) {
        guard waiting > 0 else { return }
        if let question, taskID == nil {
            // No recognized response reached an active task. Keep the original
            // question and its retry/selection context through the failure.
            app.showProblem(message)
            ask(question)
        } else if !choices.isEmpty {
            let labels = choices.enumerated().map { index, url in
                "\(index + 1). \(url.deletingLastPathComponent().lastPathComponent)/\(url.lastPathComponent)"
            }
            ask("Which folder? Say its number or give a different command.\n" + labels.joined(separator: "\n"))
        } else if focusMessage != nil || lastCommandError == "dictation_focus" {
            if literalRequest != nil, app.session?.config.isPrivate == false,
               NSWorkspace.shared.frontmostApplication?.bundleIdentifier?.lowercased() == "com.apple.reminders" {
                ask("No editable title detected. Say “new reminder” to use this text in a new title, or click a title and say “retry”.\n" + (literalRequest ?? ""))
                return
            }
            let instruction = literalRequest == nil ? "repeat your instruction" : "say “retry”"
            ask("Click an editable field (in Reminders, click the blank reminder title), then " +
                instruction + ". Nothing was typed.\n" +
                (literalRequest ?? focusMessage ?? ""))
        } else {
            app.showProblem(message)
            ask(message + "\nSay a corrected request or dismiss this message.")
        }
    }

    func reply(_ text: String? = nil) {
        if let text, waiting > 0 { lastReply = text }
        closeMic()
        // A silent desktop action has no echo. Preserve the playback tail
        // when speech was actually playing, including the last busy tick.
        if app.session?.speaker?.playingReply == true || app.testVoice?.playingReply == true {
            quietUntil = now + 0.8
        } else {
            quietUntil = max(quietUntil, now + 0.12)
        }
        if until > 0 && question == nil { until = now + 12 }
    }

    private var busy: Bool {
        app.live || app.wantsLive || app.listening || app.current != nil ||
        app.overlay.model.state == .waiting || app.session?.speaker?.playingReply == true ||
        app.testVoice?.playingReply == true
    }

    // During execution the local recognizer can only cancel or answer the
    // current confirmation. No command audio leaves this control channel.
    private var controlsOnly = false
    private var challenge: (id: String, code: String)?

    static func controlAnswer(_ text: String, code: String?) -> Bool? {
        let words = text.lowercased().split { !$0.isLetter && !$0.isNumber }.joined(separator: " ")
        if ["stop", "stop listening", "cancel", "cancel action", "cancel task"].contains(words) { return false }
        guard let code, code.count == 4, words.hasPrefix("approve "),
              words.dropFirst(8).filter({ $0 != " " }) == code else { return nil }
        return true
    }

    private func controlTick() -> Bool {
        let model = app.overlay.model
        let prompt = model.confirm
        guard waiting > 0, app.conversationActive, app.disclosureAccepted, !blocked,
              app.current != nil || prompt != nil, !app.live, !app.wantsLive, !app.listening,
              app.session?.speaker?.playingReply != true, app.testVoice?.playingReply != true,
              now >= quietUntil, MicStreamer.permission == .authorized,
              SFSpeechRecognizer.authorizationStatus() == .authorized else { return false }
        if !controlsOnly || challenge?.id != prompt?.id || now - began > 45 || now - lastAudio > 3 {
            let previous = challenge
            closeMic()
            controlsOnly = true
            if let prompt {
                challenge = previous?.id == prompt.id ? previous : (prompt.id, String(Int.random(in: 1000...9999)))
            }
            listen()
        }
        guard mic != nil else { return false }
        if clip.complete && !finishing {
            finishing = true
            request?.endAudio()
        }
        status.font = .systemFont(ofSize: 11, weight: .medium)
        render(challenge.map { "Approve " + $0.code } ?? "Working • Mic")
        return true
    }

    private func tick() {
        if waiting > 0 && now >= waiting {
            taskError("No task update. Check the brain connection and task history before retrying.")
        }
        if now < errorUntil { render("See error"); return }
        if controlTick() { return }
        if controlsOnly { closeMic() }
        if busy {
            if app.live || app.wantsLive { end() }
            else if app.listening { closeMic() }
            else { reply() }
            render(app.live || app.listening ? "Mic on" : app.overlay.model.state == .waiting ? "Confirm" : "Working")
            return
        }
        if until > 0 && now >= until && !clip.started && partial == nil { end() }
        guard !blocked, app.disclosureAccepted else { closeMic(); render("Check setup"); return }
        guard waiting == 0 else { render("Working"); return }
        if question != nil && until == 0 && !enabled { closeMic(); render("Your turn"); return }
        guard enabled || until > 0 else { render("Paused"); return }
        guard now >= quietUntil else { render("Starting"); return }
        guard MicStreamer.permission == .authorized, SFSpeechRecognizer.authorizationStatus() == .authorized else {
            fail("Allow Microphone and Speech Recognition for Freefall in System Settings → Privacy & Security, then retry."); return
        }
        if mic == nil { listen() }
        guard mic != nil else { return }
        if !finishing && now - lastAudio > 3 {
            fail("No microphone audio. Choose a working input in Settings and try again.")
            return
        }
        if clip.tooLong {
            problem("Request too long. Try a shorter instruction.")
            return
        }
        // End on a PCM pause even if the local control recognizer is late.
        // Its text never becomes the request sent to the planner.
        let stalled = partial.map { now - $0 > (clip.started ? 2.5 : 1.3) } ?? false
        if !finishing && (clip.endedWithoutPartial || stalled) {
            finishing = true
            self.partial = now
            request?.endAudio()
        }
        if finishing && now - (partial ?? began) > 5 {
            if until > 0 && clip.started && !partialText.isEmpty {
                finishClip(control: partialText)
            } else {
                problem("Speech recognition did not finish. Check the microphone input.")
            }
            return
        }
        if now - began > 50 && !clip.started { closeMic() }
        render(blocked ? "Check setup" : mic == nil ? "Starting" :
            (clip.started || partial != nil) ? "Capturing" : until > 0 ? "Listening" : "Mic ready")
    }

    private func problem(_ message: String) {
        if question == nil { end() } else { closeMic() }
        errorUntil = now + 4
        status.toolTip = message
        app.notify(CompanionNotice(short: "Voice request failed", full: message), state: .error)
        render("See error")
    }

    private func fail(_ message: String = "Allow Microphone and Speech Recognition for this copy of Freefall, then retry.") {
        blocked = true
        enabled = false
        problem(message)
    }

    private func closeMic() {
        if controlsOnly { status.font = .systemFont(ofSize: 12, weight: .medium) }
        controlsOnly = false
        challenge = nil
        generation &+= 1
        mic?.stop()
        mic = nil
        recognition?.cancel()
        recognition = nil
        request = nil
        recognizer = nil
        clip = VoiceClip()
        partialText = ""
        partial = nil
        finishing = false
    }

    private func listen() {
        guard let engine = SFSpeechRecognizer(locale: Locale(identifier: "en-US")),
              engine.supportsOnDeviceRecognition, engine.isAvailable else {
            fail("On-device US English recognition is unavailable. Enable English (US) Dictation in Keyboard settings and retry.")
            return
        }
        recognizer = engine
        let input = MicStreamer()
        input.deviceID = app.chosenMicrophone
        let audio = AppleOnDeviceSpeech.request()
        audio.shouldReportPartialResults = true
        if controlsOnly { audio.addsPunctuation = false }
        if controlsOnly {
            // Keep the challenge out of recognizer hints.
            audio.contextualStrings = ["Cancel task", "Stop listening", "Approve"]
        } else {
            audio.contextualStrings = question == nil ? ["Hey Freefall"] : ["Retry", "Try again", "Dismiss", "New reminder"]
        }
        request = audio
        mic = input
        began = now
        lastAudio = now
        let token = generation
        recognition = engine.recognitionTask(with: audio) { [weak self] result, error in
            DispatchQueue.main.async {
                guard let self, token == self.generation else { return }
                if self.controlsOnly {
                    if let result {
                        let answer = Self.controlAnswer(result.bestTranscription.formattedString, code: self.challenge?.code)
                        if answer == false, result.isFinal {
                            self.closeMic()
                            self.app.stop()
                            return
                        }
                        if result.isFinal, answer == true, let challenge = self.challenge,
                           self.app.conversationActive, self.waiting > 0,
                           let prompt = self.app.overlay.model.confirm, prompt.id == challenge.id,
                           prompt.remaining(at: BuddyModel.now) > 0,
                           self.app.session?.speaker?.playingReply != true,
                           self.app.testVoice?.playingReply != true {
                            self.app.overlay.model.answerConfirm(true, source: .voice)
                        }
                    }
                    if result?.isFinal == true || error != nil { self.closeMic() }
                    return
                }
                if let result, result.isFinal {
                    self.finishClip(control: result.bestTranscription.formattedString)
                } else if error != nil {
                    if self.until > 0 && self.clip.started {
                        self.finishClip(control: self.partialText)
                    } else {
                        self.closeMic()
                        if self.now - self.began < 1 {
                            self.fail("Local speech recognition failed. Check English Dictation and the microphone input.")
                        }
                    }
                } else if !self.finishing, let words = result?.bestTranscription.formattedString,
                          !words.isEmpty, words != self.partialText {
                    self.partialText = words
                    self.partial = self.now
                }
            }
        }
        input.onChunk = { [weak self] data in
            DispatchQueue.main.async {
                guard let self, token == self.generation, !self.finishing,
                      let buffer = AppleOnDeviceSpeech.buffer(data) else { return }
                self.lastAudio = self.now
                if self.controlsOnly {
                    self.clip.append(data)
                    if self.clip.tooLong { self.closeMic(); return }
                } else if self.until > 0 {
                    self.clip.append(data)
                    if self.clip.ready(self.partialText) {
                        self.finishClip(control: self.partialText)
                        return
                    }
                }
                audio.append(buffer)
            }
        }
        do { try input.start() } catch { fail("Cannot start the microphone. Check the selected input and Microphone permission.") }
    }

    // Apple recognition handles local controls. Only the brain interprets
    // commands, using the original audio, including for follow-up turns.
    func finishClip(control text: String) {
        let audio = clip
        closeMic()
        guard !busy, now >= quietUntil, waiting == 0 else { return }
        let words = text.lowercased().split { !$0.isLetter && !$0.isNumber }.joined(separator: " ")
        if ["stop listening", "stop", "cancel", "please stop listening"].contains(words) {
            enabled = false
            end()
            render("Paused")
            return
        }
        if enabled && ["hey freefall", "hey free fall"].contains(words) {
            beginConversation()
            return
        }
        guard until > 0 else { return }
        guard audio.started else {
            if !words.isEmpty { problem("Input too quiet. Check microphone level in Sound settings.") }
            return
        }
        guard !words.isEmpty || app.voiceStaysLocal else {
            problem("No clear speech detected. Nothing was sent. Check the microphone input.")
            return
        }
        if question != nil {
            if words == "dismiss" { end(); return }
            if ["retry", "re try", "try again", "try it again", "please retry"].contains(words), let literalRequest {
                submit(audio.chunks, retry: literalRequest)
                return
            }
            if let url = choice(words) {
                submit(audio.chunks, retry: "Open " + url.lastPathComponent, selection: url)
                return
            }
        }
        submit(audio.chunks)
    }

    func submit(_ chunks: [Data], retry: String? = nil, selection: URL? = nil) {
        guard !chunks.isEmpty, until > 0, waiting == 0, !busy else { return }
        guard app.disclosureAccepted else { end(); app.showDisclosure(); return }
        if let issue = app.checkReadiness(for: .spoken) {
            problem(issue.full)
            return
        }
        guard app.voiceStaysLocal || app.defaults.bool(forKey: "handsFreeProviderAudio") else {
            problem("Speech settings changed. Click the Drop to review where requests go.")
            return
        }
        guard let session = app.session, app.status == .connected else {
            problem("Brain disconnected. Open Freefall and retry the connection.")
            return
        }
        let retryID = question == nil ? nil : literalID
        prepareTurn(selection: selection)
        app.overlay.model.set(state: .thinking)
        if let retry {
            session.retrySpoken(retry)
            return
        }
        session.resumeInput()
        session.beginTalk()
        for chunk in chunks { app.sendTalkChunk(chunk) }
        session.endAudio(retryDictation: retryID, answerTo: answerTo)
    }
}
