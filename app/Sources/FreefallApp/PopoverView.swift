import FreefallClient
import FreefallCore
import SwiftUI

/// Shared command surface for the floating panel and menu bar.
struct PopoverView: View {
    @ObservedObject var state: AppState
    var openSettings: () -> Void = {}
    var openHistory: () -> Void = {}
    /// The tallest the box may be on the screen it opens on
    /// (`CommandBox.maxHeight`); nil for previews and `--shot` renders.
    var maximumHeight: CGFloat?
    @ViewState private var activityHeight: CGFloat = 0
    @FocusState var askFocused: Bool

    /// The controller for the popover or the floating window. AppKit places
    /// the popover from the view's size when the controller is attached, so
    /// the measured size is set first: a size that changed after placing
    /// pushed the box past the screen edge or under the menu bar (#854, #1007).
    func makeController() -> NSHostingController<PopoverView> {
        let host = NSHostingController(rootView: self)
        host.sizingOptions = [.preferredContentSize]
        host.view.setFrameSize(host.preferredContentSize)
        return host
    }

    var body: some View {
        VStack(spacing: 0) {
            header.padding(.horizontal, 14).padding(.top, 12).padding(.bottom, 10)
            if let note = state.brainNote, state.status != .connected {
                brainProblem(note).padding(.horizontal, 14).padding(.bottom, 10)
            }
            if state.status == .connected {
                sending.padding(.horizontal, 14).padding(.bottom, 10)
            }
            if let offer = state.modelOffer {
                modelOffer(offer).padding(.horizontal, 14).padding(.bottom, 10)
            }
            askField.padding(.horizontal, 14)
            talkHint.padding(.horizontal, 14).padding(.top, 6)
            if let note = state.talkMovedNote ?? state.shortcutNote {
                shortcutNotice(note, dismissable: state.talkMovedNote != nil).padding(.horizontal, 14).padding(.top, 6)
            }
            if let note = state.updateNote {
                updateNotice(note).padding(.horizontal, 14).padding(.top, 6)
            }
            mode.padding(.horizontal, 14).padding(.top, 10).padding(.bottom, 12)
            if maximumHeight != nil && (state.answer != nil || state.current != nil) {
                // Scroll only the answer and recent steps. Keep controls visible.
                ScrollView {
                    activity.onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { activityHeight = $0 }
                }
                .frame(idealHeight: activityHeight, maxHeight: activityHeight)
                .scrollBounceBehavior(.basedOnSize)
            } else if maximumHeight == nil {
                activity
            }
        }
        .frame(width: 432)
        .frame(maxHeight: maximumHeight)
        .fixedSize(horizontal: false, vertical: true)
        .background(P.surface.opacity(Theme.Accessibility.reduceTransparency ? 1 : 0))
    }

    private var activity: some View {
        VStack(spacing: 0) {
            if let a = state.answer {
                Divider().overlay(P.hairline)
                answerCard(a).padding(14)
            }
            if let t = state.current {
                Divider().overlay(P.hairline)
                now(t).padding(14)
            }
        }
    }

    var statusText: (String, Color) {
        if state.label == .waiting { return ("Waiting for you", P.hold) }
        if state.listening { return ("Listening", P.canopy) }
        switch state.status {
        case .off: return ("Offline", P.ink2)
        case .connecting: return ("Connecting", P.hold)
        case .unreachable: return ("Connection failed", P.cutaway)
        case .connected: break
        }
        if state.transcribing { return ("Transcribing", P.sky) }
        if state.commandResult == .error { return ("Error", P.cutaway) }
        if state.commandResult == .paused { return ("Stopped", P.hold) }
        if state.label == .working { return ("Acting", P.canopy) }
        if state.current != nil || state.label == .thinking { return ("Planning", P.sky) }
        if state.live { return ("Live mic on", P.canopy) }
        if state.commandResult == .done { return ("Completed", P.landed) }
        return ("Ready", P.landed)
    }

    /// Why the brain is not there, in plain words, with a retry.
    func brainProblem(_ note: String) -> some View {
        let failed: Bool = { if case .unreachable = state.status { return true }; return false }()
        return HStack(alignment: .top, spacing: 8) {
            if failed {
                Image(systemName: "exclamationmark.triangle.fill").font(.system(size: 11)).foregroundStyle(P.cutaway)
            } else {
                ProgressView().controlSize(.mini)
            }
            Text(note).font(T.callout).foregroundStyle(P.ink2).fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            Spacer(minLength: 0)
            if failed { Button("Retry") { state.connect() }.buttonStyle(LinkButton()) }
        }
        .accessibilityElement(children: .combine)
    }

    /// The selected model cannot do real work (the Demo model, or no key):
    /// say so plainly and offer one click to a model that can.
    func modelOffer(_ offer: ModelChoice.Offer) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill").font(.system(size: 11)).foregroundStyle(P.hold)
                Text(offer.note).font(T.callout).foregroundStyle(P.ink).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .accessibilityElement(children: .combine)
            HStack(spacing: 10) {
                Button(offer.title) { if !state.acceptModelOffer() { openSettings() } }.buttonStyle(PrimaryButton())
                if offer.provider != nil {
                    Button("Other models") { openSettings() }.buttonStyle(LinkButton())
                }
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.card).fill(P.surfaceSunken))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.card).stroke(P.hold.opacity(0.6), lineWidth: 1))
        .onAppear { if state.chatgptSignIn == .unchecked { state.checkChatGPTPlan() } }
    }

    /// What streams, and to whom, while connected.
    var sending: some View {
        HStack(spacing: 6) {
            Circle().fill(P.canopy).frame(width: 6, height: 6)
            Text(state.sendingText).font(T.callout).foregroundStyle(P.ink2).lineLimit(2)
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
    }

    var header: some View {
        HStack(spacing: 8) {
            DropMark(size: 18)
            Text("Freefall").font(T.headline).foregroundStyle(P.ink)
            Circle().fill(statusText.1).frame(width: 7, height: 7)
            Text(statusText.0).font(T.label).foregroundStyle(P.ink2)
                .accessibilityLabel("Status, \(statusText.0)")
            Spacer()
            Button { state.stop() } label: {
                HStack(spacing: 5) {
                    Image(systemName: "stop.fill").foregroundStyle(P.cutaway)
                    Text("Stop").font(T.label)
                    Keycap(text: "Esc")
                }.padding(.horizontal, 8).frame(height: 28)
                    .background(P.surfaceSunken, in: Capsule())
            }
            .buttonStyle(.plain).keyboardShortcut(.cancelAction)
            .help("Stop here with Esc. Press Esc twice in other apps.")
            .accessibilityLabel("Stop task or recording")
            Menu {
                Button("Settings…", action: openSettings)
                Button("History…", action: openHistory)
                Divider()
                Toggle("Live voice and screen", isOn: Binding(get: { state.live }, set: { state.setLive($0) }))
                    .disabled(state.voiceKeptLocal || state.voiceStaysLocal)
                Divider()
                Button("Quit Freefall") { NSApp.terminate(nil) }
            } label: { Image(systemName: "ellipsis.circle").font(.system(size: 18)) }
            .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel("Settings, history and more")
        }
    }

    var askField: some View {
        HStack(spacing: 10) {
            Button { state.listening ? state.stopListening() : state.startListening() } label: {
                Image(systemName: state.listening ? "checkmark" : "mic.fill")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundStyle(state.listening ? Color.white : P.ink)
                    .frame(width: 36, height: 36)
                    .background(state.listening ? P.canopyDeep : P.surface, in: Circle())
            }
            .buttonStyle(.plain)
            .disabled(state.live || state.transcribing || state.label == .waiting)
            .accessibilityLabel(state.listening ? "Finish and run voice command" : "Start voice command")
            .help("Talk: hold \(state.companion.talk.display)")
            if state.listening {
                Image(systemName: "waveform").foregroundStyle(P.canopy)
                Text("Listening…").font(T.title)
                Spacer()
                Text("Click ✓ to finish").font(T.callout).foregroundStyle(P.ink2)
            } else {
                TextField("Type a command", text: $state.draft)
                    .textFieldStyle(.plain).font(.system(size: 15))
                    .foregroundStyle(P.ink).focused($askFocused)
                    .accessibilityLabel("Command").onSubmit { state.ask(state.draft) }
                    .disabled(state.transcribing || state.label == .waiting)
                Button { state.ask(state.draft) } label: {
                    Image(systemName: "arrow.up.circle.fill").font(.system(size: 27))
                }.buttonStyle(.plain).foregroundStyle(P.ink)
                    .disabled(state.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ||
                              state.transcribing || state.label == .waiting)
                    .accessibilityLabel("Run typed command")
            }
        }
        .padding(.horizontal, 8).frame(height: 52)
        .background(P.surfaceSunken, in: RoundedRectangle(cornerRadius: 15))
        .overlay(RoundedRectangle(cornerRadius: 15).stroke(askFocused || state.listening ? P.canopy : P.hairline, lineWidth: 1))
    }

    /// The talk shortcut, in words, right under the field (users asked for a
    /// shortcut that already existed), plus the instant commands.
    var talkHint: some View {
        HStack(spacing: 6) {
            Text("Hold")
            Keycap(text: state.companion.talk.display)
            Text("to talk")
            Spacer()
            if state.commandResult == .error {
                Button("Retry by voice") { state.startListening() }.buttonStyle(LinkButton())
                    .disabled(state.live || state.label == .waiting)
            } else {
                Text(state.effectiveMode.title).font(T.label)
            }
        }.font(T.callout).foregroundStyle(P.ink2)
    }

    /// Under the talk hint: the shortcut was changed for this Mac, or the
    /// chosen one is held by macOS or another app (also in Settings > Shortcuts).
    func shortcutNotice(_ note: String, dismissable: Bool) -> some View {
        HStack(alignment: .top, spacing: 6) {
            Image(systemName: "keyboard").font(.system(size: 10)).foregroundStyle(P.hold)
            Text(note).font(T.caption).foregroundStyle(P.ink2).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if dismissable {
                Button("OK") { state.talkMovedNote = nil }.buttonStyle(LinkButton())
            } else {
                Button("Change") { openSettings() }.buttonStyle(LinkButton())
            }
        }
    }

    /// The opt-in daily check found a newer release: it only tells, the user downloads.
    func updateNotice(_ note: String) -> some View {
        HStack(alignment: .top, spacing: 6) {
            Image(systemName: "arrow.down.circle").font(.system(size: 10)).foregroundStyle(P.sky)
            Text(note).font(T.caption).foregroundStyle(P.ink2).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Button("Download…") { state.openUpdate() }.buttonStyle(LinkButton())
            Button("Later") { state.updateNote = nil }.buttonStyle(LinkButton())
        }
        .accessibilityElement(children: .contain)
    }

    /// The effective mode can differ from the saved one during onboarding.
    var mode: some View {
        VStack(alignment: .leading, spacing: 6) {
            ModeSegments(mode: $state.mode, driveAllowed: state.driveConsent)
                .disabled(state.listening || state.transcribing || state.current != nil || state.label == .waiting)
            Text(state.effectiveMode.note).font(T.callout).foregroundStyle(P.ink2)
        }
    }

    /// The latest answer in words: copy it, or type it into the field you were in.
    func answerCard(_ text: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionHeader(text: state.answerIsProblem ? "What happened" : "Answer",
                          trailing: AnyView(Button("Dismiss") { state.answer = nil }.buttonStyle(LinkButton())))
            Text(text).font(T.body).foregroundStyle(P.ink).lineLimit(6).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 8) {
                Button("Copy") { state.copyAnswer() }.buttonStyle(SecondaryButton())
                if !state.answerIsProblem {  // an error is for reading, never for typing into an app
                    Button("Insert") { state.insertAnswer() }.buttonStyle(SecondaryButton())
                        .help("Types the answer into the field you were in, through the safety checks, in the current mode.")
                } else {
                    Button("Copy a report") { state.copyReport() }.buttonStyle(SecondaryButton())
                        .help(DiagnosticReport.contents)
                }
                Spacer()
                if let note = state.answerNote { Text(note).font(T.caption).foregroundStyle(P.ink2) }
            }
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.card).fill(P.surfaceSunken))
    }

    func now(_ t: TaskRecord) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack {
                Text(t.title).font(T.headline).lineLimit(1).truncationMode(.middle)
                Spacer()
                let count = t.steps.filter { $0.status == .done }.count
                Text(count == 1 ? "1 step done" : "\(count) steps done")
                    .font(T.callout).foregroundStyle(P.ink2)
            }
            ForEach(t.steps.suffix(2)) { step in
                stepRow(step, time: Date.timeIntervalSinceReferenceDate)
            }
        }.foregroundStyle(P.ink)
    }

    func stepRow(_ s: Step, time: Double) -> some View {
        HStack(spacing: 8) {
            StepGlyph(status: s.status, time: time).background(Circle().fill(P.surfaceSunken))
            Text(s.text).font(s.status == .active || s.status == .waiting ? T.headline : T.body)
                .foregroundStyle(s.status == .todo ? P.ink3 : P.ink).lineLimit(1)
            Spacer()
            if s.status == .waiting {
                Text("in \(state.countdown) s").font(T.mono).foregroundStyle(P.hold)
            } else if s.totalMs > 0 {
                Text(String(format: "%.1f s", s.totalMs / 1000)).font(T.mono.monospacedDigit()).foregroundStyle(P.ink3)
            }
        }
        .frame(height: 24)
        .accessibilityElement(children: .combine)
        .accessibilityValue("\(s.status.rawValue), \(String(format: "%.1f", s.totalMs / 1000)) seconds")
    }

}
