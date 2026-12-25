import FreefallClient
import FreefallCore
import SwiftUI

/// Where a pasted key is: not checked yet, being checked, or the answer.
enum KeyCheckPhase: Equatable {
    case idle, checking(UUID), saveFailed
    case done(KeyCheck.Verdict)
}

/// Editing invalidates the old verdict immediately. Give each submission its
/// own identity because a user can edit a key and then paste the same text again.
struct OnboardingKeyForm {
    private(set) var draft = KeychainDraft()
    private(set) var phase: KeyCheckPhase

    init(phase: KeyCheckPhase = .idle) { self.phase = phase }

    var value: String {
        get { draft.value }
        set {
            guard newValue != draft.value else { return }
            draft.value = newValue
            phase = .idle
        }
    }

    var checking: Bool {
        if case .checking = phase { return true }
        return false
    }

    mutating func beginReplacement() {
        draft.beginReplacement()
        phase = .idle
    }

    mutating func beginCheck() -> UUID? {
        guard draft.canSave, !checking else { return nil }
        let id = UUID()
        phase = .checking(id)
        return id
    }

    /// Returns true only when this draft was written to the Keychain.
    mutating func finish(_ id: UUID, verdict: KeyCheck.Verdict, using persist: (String) -> Bool) -> Bool {
        guard phase == .checking(id) else { return false }
        guard verdict.saves else { phase = .done(verdict); return false }
        return save(verdict, using: persist)
    }

    mutating func saveUnchecked(using persist: (String) -> Bool) -> Bool {
        save(.notVerified, using: persist)
    }

    private mutating func save(_ verdict: KeyCheck.Verdict, using persist: (String) -> Bool) -> Bool {
        let saved = draft.save(using: persist)
        phase = saved ? .done(verdict) : .saveFailed
        return saved
    }
}

/// Step 1, Agent: accounts already signed in on this Mac first ("Use
/// ChatGPT"), then Configure manually (a key into the login Keychain,
/// checked before it is saved, or Ollama on this Mac), then the Demo model.
extension OnboardingView {
    static let manualProviders: [(value: String, title: String)] = [
        ("OpenAI", "OpenAI"), ("Anthropic", "Anthropic"), ("Gemini", "Gemini"),
        ("OpenRouter", "OpenRouter"), ("DeepSeek", "DeepSeek"), ("Local", "Ollama"),
    ]

    var chosen: BrainLaunch.Provider { BrainLaunch.provider(named: state.provider) }
    var hasKey: Bool { chosen.keyAccount.map { state.keyIsSaved($0) } ?? true }

    var checkingAccounts: Bool { state.agentAccounts.isEmpty || state.agentAccounts.values.contains(.checking) }
    var signedInCLIs: [AgentCLI] { AgentAccounts.signedIn(state.agentAccounts) }

    /// Open when nothing is signed in, or when a manual provider is already
    /// set up (its key saved, or Ollama). A first run on the default provider
    /// with no key and a signed-in account keeps it folded: the account comes first.
    var showManual: Bool {
        let manual = Self.manualProviders.contains { $0.value == state.provider }
        return manualOpen ?? (signedInCLIs.isEmpty && !checkingAccounts || manual && hasKey)
    }

    /// Who receives data with this provider, from the same rule as the
    /// disclosure (Live off, as it is during setup).
    func dataLine(_ provider: String) -> String {
        let model = provider == state.provider ? state.model : ModelChoice.preselectedModel(provider: provider)
        let r = Disclosure.recipients(provider: provider, model: model, liveProvider: nil,
                                      openAIKey: state.keyIsSaved("OPENAI_API_KEY"),
                                      localBaseURL: state.localBaseURL, voiceLocal: state.voiceStaysLocal)
        return r.isEmpty ? L10n.tr("Data stays on this Mac") : L10n.tr("Data goes to %@", Disclosure.list(r))
    }

    func pick(_ name: String) {
        let before = state.provider
        state.chooseModel(name)  // restarts a running brain (Run onboarding again)
        if state.provider != before {
            keyForm = OnboardingKeyForm()
        }
    }

    /// Under the Demo model. Not "nothing leaves this Mac": with a saved key,
    /// speech to text and the safety check still go to that company.
    static let demoLine = L10n.tr("Demo runs on this Mac and never acts. It shows a plan and where it would act. Pick a real model to get work done.")

    static let firstLookHint = L10n.tr("A dry run with no model, no key and no permission: Freefall turns the words into a ")
        + "scroll and shows it. Nothing moves, nothing is captured and nothing leaves this Mac."

    /// What the first look did, in one line; nil before it ran.
    var firstLookLine: String? {
        switch state.firstLookState {
        case .idle: return nil
        case .running: return state.brainNote ?? L10n.tr("Starting Freefall on this Mac")
        case .done:
            let time = state.firstLookMS.map { " in \($0) ms" } ?? ""
            return L10n.tr("Done%@: “%@” became a scroll, with no model. Dry run, nothing moved.", time, AppState.instantDemoText)
        case .failed(let why): return why
        }
    }

    /// "See it work first", before any choice: the instant dry run (OnboardingFlow.firstLookAllowed).
    @ViewBuilder var firstLookSection: some View {
        if state.firstLookAvailable || state.firstLookState != .idle {
            HStack(spacing: 10) {
                Button(state.firstLookState == .idle ? L10n.tr("See it work first: try “%@”", AppState.instantDemoText)
                                                     : L10n.tr("Try “%@” again", AppState.instantDemoText)) {
                    state.runFirstLook()
                }
                .buttonStyle(OBTextButton(accent: true))
                .disabled(state.firstLook || !state.firstLookAvailable)
                .obControl(L10n.tr("See it work first: try %@", AppState.instantDemoText), hint: Self.firstLookHint)
                if let line = firstLookLine {
                    Text(line).font(.callout).foregroundStyle(OB.ink2).lineLimit(2)
                        .obLabel(line)
                }
            }
        }
    }

    @ViewBuilder var agentStep: some View {
        VStack(alignment: .leading, spacing: 16) {
            firstLookSection
            signedInSection
            manualSection
            if state.provider == "Demo" {
                HStack(spacing: 10) {
                    OBStatusTag(on: true, onText: L10n.tr("Demo model"))
                    Text(Self.demoLine).font(.callout).foregroundStyle(OB.ink2).fixedSize(horizontal: false, vertical: true)
                }
            } else {
                Button(L10n.tr("Just looking? Use the Demo model")) { pick("Demo") }
                    .buttonStyle(OBTextButton(accent: true))
                    .obControl(L10n.tr("Just looking? Use the Demo model"), hint: L10n.tr("A scripted model with no key and no network, for a first look"))
            }
        }
        // Ask each agent CLI whether it is signed in, once, when this page shows.
        .onAppear { if state.agentAccounts.isEmpty && !isStatic { state.checkAgentAccounts() } }
    }

    // MARK: Signed in on this Mac

    @ViewBuilder var signedInSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(L10n.tr("Signed in on this Mac")).font(.system(.headline)).foregroundStyle(OB.ink)
                    .obLabel(L10n.tr("Signed in on this Mac")).accessibilityAddTraits(.isHeader)
                Spacer()
                Button(L10n.tr("Check again")) { state.checkAgentAccounts() }
                    .buttonStyle(OBTextButton(accent: true))
                    .disabled(checkingAccounts && !state.agentAccounts.isEmpty)
                    .obControl(L10n.tr("Check again"), hint: "Asks the Codex, Claude and Antigravity command line tools again whether they are signed in")
            }
            if checkingAccounts {
                HStack(spacing: 8) {
                    if isStatic { Image(systemName: "hourglass").foregroundStyle(OB.ink2) } else { ProgressView().controlSize(.small) }
                    Text(L10n.tr("Looking for agents signed in on this Mac")).font(.callout).foregroundStyle(OB.ink2)
                }
                .obLabel(L10n.tr("Looking for agents signed in on this Mac"))
            } else if signedInCLIs.isEmpty {
                Text(L10n.tr("No signed-in agent found on this Mac. Set one up below."))
                    .font(.callout).foregroundStyle(OB.ink2)
                    .obLabel(L10n.tr("No signed-in agent found on this Mac. Set one up below."))
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(signedInCLIs.enumerated()), id: \.element) { i, cli in
                        if i > 0 { Rectangle().fill(OB.line).frame(height: 1).padding(.leading, 58) }
                        accountRow(cli)
                    }
                }
                .background(RoundedRectangle(cornerRadius: 14).fill(OB.card))
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(OB.line, lineWidth: 1))
            }
            if !checkingAccounts, [.signedOut, .apiKeyOnly].contains(state.agentAccounts[.codex]) || state.chatgptSigningIn != .idle {
                VStack(alignment: .leading, spacing: 6) {
                    Text(L10n.tr("Codex is on this Mac but not signed in with ChatGPT. Sign in to use your ChatGPT plan, with no API key."))
                        .font(.callout).foregroundStyle(OB.ink2).fixedSize(horizontal: false, vertical: true)
                    ChatGPTSignInControls(state: state)
                }
            }
            Text(L10n.tr("Freefall only asks each tool whether it is signed in. It never opens their sign-in files."))
                .font(.caption).foregroundStyle(OB.ink2)
        }
    }

    func accountIcon(_ cli: AgentCLI) -> String {
        switch cli {
        case .codex: return "bubble.left.and.text.bubble.right.fill"
        case .claude: return "asterisk"
        case .antigravity: return "triangle.fill"
        }
    }

    func accountRow(_ cli: AgentCLI) -> some View {
        let selected: Bool = {
            switch cli.route {
            case .provider(let name): return state.provider == name
            case .manual: return false
            }
        }()
        return HStack(spacing: 12) {
            Image(systemName: accountIcon(cli)).font(.system(size: 16, weight: .semibold))
                .foregroundStyle(selected ? OB.actionText : OB.ink)
                .frame(width: 34, height: 34)
                .background(RoundedRectangle(cornerRadius: 9).fill(selected ? OB.action : OB.surface))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(cli.accountName).font(.system(.body, weight: .semibold)).foregroundStyle(OB.ink)
                    Text(L10n.tr("Signed in on this Mac")).font(.callout).foregroundStyle(OB.ink2)
                }
                Text(cli.cardLine).font(.callout).foregroundStyle(OB.ink2).fixedSize(horizontal: false, vertical: true)
                if case .provider(let name) = cli.route {
                    Text(dataLine(name)).font(.system(.callout, weight: .semibold)).foregroundStyle(OB.ink)
                }
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 8)
            if selected {
                Label(L10n.tr("Selected"), systemImage: "checkmark.circle.fill")
                    .font(.system(.callout, weight: .semibold)).foregroundStyle(OB.accentText).labelStyle(.titleAndIcon)
                    .obLabel(L10n.tr("%@: selected", cli.accountName))
            } else {
                Button(cli.buttonTitle) { use(cli) }
                    .buttonStyle(OBSecondaryButton())
                    .obControl(cli.buttonTitle, hint: cli.cardLine)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
    }

    func use(_ cli: AgentCLI) {
        switch cli.route {
        case .provider(let name): pick(name)
        case .manual(let name):
            pick(name)
            withAnimation(pageAnimation) { manualOpen = true }
        }
    }

    // MARK: Configure manually

    @ViewBuilder var manualSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Button { withAnimation(pageAnimation) { manualOpen = !showManual } } label: {
                Label(L10n.tr("Configure manually"), systemImage: showManual ? "chevron.down" : "chevron.right")
                    .labelStyle(.titleAndIcon)
            }
            .buttonStyle(OBTextButton())
            .obControl(L10n.tr("Configure manually"), hint: L10n.tr("An API key, kept in the Keychain, or a model running on this Mac"),
                       value: showManual ? L10n.tr("Open") : L10n.tr("Closed"))
            if showManual {
                VStack(alignment: .leading, spacing: 10) {
                    OBSegments(label: L10n.tr("Provider"), options: Self.manualProviders,
                               selection: Binding(get: { state.provider }, set: { pick($0) }))
                    if Self.manualProviders.contains(where: { $0.value == state.provider }) {
                        if state.provider == "Local" {
                            Text(BrainLaunch.localPullHint(model: state.model))
                                .font(.callout).foregroundStyle(OB.ink2).fixedSize(horizontal: false, vertical: true)
                        } else {
                            keyRow
                        }
                        modelRow
                        ModelPicksNote(provider: state.provider, model: state.model)
                        Text(dataLine(state.provider)).font(.system(.callout, weight: .semibold)).foregroundStyle(OB.ink)
                    }
                    if !state.chatgptSignIn.usable, state.chatgptSignIn != .unchecked, state.chatgptSignIn != .missing {
                        Label(L10n.tr("ChatGPT plan: %@", state.chatgptSignIn.summary), systemImage: "info.circle")
                            .font(.callout).foregroundStyle(OB.ink2).fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(14)
                .background(RoundedRectangle(cornerRadius: 14).fill(OB.card))
            }
        }
    }

    @ViewBuilder var keyRow: some View {
        if let account = chosen.keyAccount {
            HStack(spacing: 10) {
                if hasKey && !keyForm.draft.replacing {
                    OBStatusTag(on: true, onText: keyForm.phase == .done(.notVerified) ? L10n.tr("Key saved, not verified") : L10n.tr("Key saved in Keychain"))
                    Button(L10n.tr("Replace")) { keyForm.beginReplacement() }.buttonStyle(OBTextButton(accent: true))
                        .obControl(L10n.tr("Replace key"), hint: L10n.tr("Paste a new %@ key", chosen.name))
                } else {
                    Group {
                        if isStatic {
                            OBFieldLook(text: L10n.tr("Paste your %@ key", chosen.name), placeholder: true)
                        } else {
                            SecureField(L10n.tr("Paste your %@ key", chosen.name), text: $keyForm.value)
                                .textFieldStyle(.roundedBorder).font(.body)
                                .onSubmit(checkAndSaveKey)
                        }
                    }
                    .obControl(L10n.tr("%@ API key", chosen.name), hint: L10n.tr("Checked with %@, then saved to the login Keychain, never to a file. Return does this.", chosen.name))
                    Button(keyForm.checking ? L10n.tr("Checking") : L10n.tr("Check and save"), action: checkAndSaveKey)
                        .buttonStyle(OBSecondaryButton())
                        .disabled(!keyForm.draft.canSave || keyForm.checking)
                        .obControl(L10n.tr("Check and save key"), hint: L10n.tr("Asks %@ whether the key works (a free request, no screenshot), then saves it to the login Keychain", chosen.name))
                }
            }
            if case .done(let verdict) = keyForm.phase {
                HStack(spacing: 10) {
                    Label(verdict.message, systemImage: verdict.saves ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                        .font(.callout).foregroundStyle(verdict.saves ? OB.ok : OB.ink)
                        .fixedSize(horizontal: false, vertical: true)
                        .obLabel(verdict.message)
                    if (verdict == .unreachable || verdict == .refused) && keyForm.draft.canSave {
                        Button(L10n.tr("Save without checking")) {
                            if keyForm.saveUnchecked(using: { KeychainStore.save($0, account: account) }) {
                                state.keySaved(account: account)
                            }
                        }
                        .buttonStyle(OBTextButton(accent: true))
                            .obControl(L10n.tr("Save without checking"), hint: L10n.tr("Saves the key to the login Keychain without asking %@", chosen.name))
                    }
                }
            }
            if keyForm.phase == .saveFailed {
                Label(L10n.tr("Could not save to Keychain. Try again."), systemImage: "exclamationmark.triangle.fill")
                    .font(.callout).foregroundStyle(OB.ink)
            }
            Text(L10n.tr("Get one at %@. Kept as %@ in your login Keychain.", chosen.keyHint, account))
                .font(.callout).foregroundStyle(OB.ink2)
        }
    }

    var modelRow: some View {
        HStack(spacing: 10) {
            Text(L10n.tr("Model")).font(.system(.callout, weight: .semibold)).foregroundStyle(OB.ink2)
            Group {
                if isStatic {
                    OBFieldLook(text: state.model, mono: true).frame(width: 220)
                } else {
                    TextField(L10n.tr("Model"), text: $state.model).font(.system(.body, design: .monospaced))
                        .textFieldStyle(.roundedBorder).frame(width: 220)
                        .onSubmit { state.applyBrainSettings() }  // as in Settings: a running brain picks it up
                }
            }
            .obControl(L10n.tr("Model name"), hint: L10n.tr("The model id for %@. The default is fine.", chosen.name))
        }
    }

    /// Asks the provider whether the key works (one free request, no
    /// screenshot), then saves it. A refused key is not saved; with no answer
    /// the user may save it anyway.
    func checkAndSaveKey() {
        guard let account = chosen.keyAccount, let id = keyForm.beginCheck() else { return }
        let provider = chosen.name, key = keyForm.value
        Task { @MainActor in
            // Where the brain will send this key: a custom base URL (a gateway) when one is set.
            let base = KeyCheck.vendor(provider: provider).flatMap { state.brainBaseURL(vendor: $0) }
            let cleartext = ProcessInfo.processInfo.environment["FREEFALL_ALLOW_CLEARTEXT_BASE_URL"] == "1"
            let verdict = await KeyCheck.check(provider: provider, key: key, baseURL: base, allowCleartext: cleartext,
                                               send: Self.send)
            guard state.provider == provider, keyForm.value == key else { return }
            if keyForm.finish(id, verdict: verdict, using: { KeychainStore.save($0, account: account) }) {
                state.keySaved(account: account)
            }
        }
    }

    /// The key check's network: an ephemeral session (no cookies, no cache).
    static func send(_ request: URLRequest) async -> Int? {
        let session = URLSession(configuration: .ephemeral)
        defer { session.finishTasksAndInvalidate() }
        guard let (_, response) = try? await session.data(for: request) else { return nil }
        return (response as? HTTPURLResponse)?.statusCode
    }
}
