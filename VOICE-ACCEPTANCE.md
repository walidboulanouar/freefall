# Freefall conversation acceptance plan

The baseline is the early macOS conversation prototype. [OpenAI’s announcement](https://openai.com/index/meet-skydive/) including the Windows update is the scope. Rows are in implementation order. “Supported” describes code present at baseline, not a successful test on this Mac. Use disposable drafts, a local test page and Dry-run for risky actions.

| # | User capability | Baseline and implementation | Acceptance through the Mac app |
|---|---|---|---|
| 1 | First use, desktop icon and Dock entry | Partial. Onboarding, Drop and menu already exist. Add a session control and optional Dock presence. | From a fresh profile decline microphone access without capture, then allow it. Launch from menu and Dock, reach the same control. |
| 2 | Keyboard start and same-key exit | Partial. Preserve hold-to-talk and add a session toggle. | Toggle twice. Check mic release, then hold ⌃Space and say “Open Calculator.” |
| 3 | Immediate stop, double Escape, user takeover | Partial. Route exit through Stop, keep input arbitration. | While acting try on-screen Stop, double Esc, shortcut and physical pointer takeover separately. No later queued click should run. |
| 4 | Speak naturally or type, alternate mid-session | Partial. Bridge text and push-to-talk to the active conversation. | Start once, type “Open Google Chrome,” say “Open a new tab,” then type a refinement. |
| 5 | Understand the screen, click, type, navigate across apps | Supported. Preserve frame capture, AX, planner and gated event posting. | From the Drop say “Open Google Chrome,” “Open a new tab,” “Click the Chrome menu button” once each. Check one tab, visible menu, no reactivation. Dictate into a blank editor. |
| 6 | Multi-step work, refinements and redirection | Partial. Carry successful quick actions into allowed context, preserve prior folder and cancellation. | Open my Offers folder → Open Fidelity once each. Check the exact child. Stop a longer task, give a different command and verify the original stops. |
| 7 | Clarification and retry (additional requirement) | Partial. Keep a readable prompt through mic changes and allow typed replies. | Trigger a question, wait 5 seconds, answer it, then repeat with × and Stop. Check exactly one resulting action and none on dismissal. |
| 8 | Watch activity, receive on-screen text and progress | Supported. Keep the companion, answer card and task history. | Ask what is on screen with speech output off. Read the overlay and inspect the steps. |
| 9 | Sketch, annotate and teach unfamiliar workflows | Supported. Existing drawing and Guide modes. | In Guide ask for a simple diagram and a circle around a visible control. Confirm no click, then clear the drawing. |
| 10 | Ask for text and background colors | Missing. Add local overlay color commands for speech and text. | Ask for yellow text on a black background, inspect an answer and question, then restore defaults. |
| 11 | Adjust pointer speed, follow clicks | Partial. Existing speed controls the companion. Apply pacing to actual pointer commands. | Compare Slow and Fast on a sequence of clicks. Verify Stop cancels during the delay. |
| 12 | Continuous desktop and voice streaming, time-aware interaction | Partial. Live supports realtime backends with sampled frames and provider-specific audio. | With an authorized Live provider, change the screen while talking, ask what changed and interrupt its reply. |
| 13 | Begin work before speech ends | Partial. Live can receive actions during speech. Standard voice finalizes each turn before acting. | In Live describe a multi-part benign task slowly and check whether the first action precedes speech end. |
| 14 | Low latency, selectable inference performance and plan usage | Partial. Local shortcuts and model picker exist. Keep timing and distinguish local pacing from billing. | Compare posted-action timing with the same model. Verify no claims of proprietary speed or quota entitlement. |
| 15 | Check unsafe actions and answers before delivery | Partial. Preserve action gate and provider safeguards. Check local output protection. | Use synthetic sensitive text and a risky action in a fixture. Check refusal before exposure or posting. |
| 16 | Sensitive-action review with time to intervene | Supported. Keep safety approval separate from open-ended questions. | In a test fixture request a risky operation, cancel the review and verify nothing changes. |
| 17 | Media privacy, transcript and action records | Partial. Audit capture, audio, history and provider boundaries. | Run one local turn. Inspect local history, logs and provider settings. Verify pause ends mic access. |
| 18 | Platform availability and account eligibility | Partial. Freefall is a separate app. Document platform and service boundaries. | Launch the signed Mac build, inspect available providers and test a local action without planning quota. |

Speed ratios and benchmark results are measurements of another product. Network response time, page readiness and app rate limits remain constraints. The examples of creative work and accessibility use the same speech, action, teaching and feedback capabilities above.

## Implementation and verification on macOS

Checked December 22, 2026. “Automated” includes local fixtures and simulated commands. It does not establish a successful physical microphone run. The local app was signed with Freefall Local Signing and launched with `make open` from `~/Applications/Freefall Hands-Free/Freefall.app`. Its readiness file reported the ChatGPT plan, all four permissions, screen frames received and no setup errors. The isolated onboarding self-test used the Demo provider and gray frames.

| # | Delivered or remaining limit | Evidence |
|---|---|---|
| 1 | Menu action and optional Dock menu. Existing disclosure and setup preserved. | Signed launch and five-step Demo onboarding passed. Dock and fresh TCC consent untested. |
| 2 | ⌃⇧F toggles the conversation. ⌃Space still uses the upstream talk path. | Automated hotkey and audio tests. No physical toggle check. |
| 3 | Session Stop clears listening, queued commands and held input. Drive honors takeover. Background allows simultaneous user activity by design. | Automated cancellation tests. Physical takeover during a glide untested. |
| 4 | Typed replies, push to talk and Drop share turn state. Live text uses the active backend or reports a specific failure. | Mixed-input Swift test and fake Live socket test passed. |
| 5 | Retained screen and AX execution, literal dictation and Chrome controls. | Real frames received. Three-turn submission test passed. Live Mac pass. The user confirmed all three Chrome actions in one voice session. History shows a workspace launch, tab key event and AX menu press. |
| 6 | Successful quick navigation can enter existing scoped planner history with Memory enabled. Folder resolution retains the previous result across mixed turns. | Local socket test and temporary Offers/Fidelity tree including a duplicate passed. Live Mac pass. The user confirmed Offers followed by Fidelity in one conversation. History records one successful workspace open per request. |
| 7 | Keep the question while switching input or awaiting recognition. Clear it when an answer starts, on dismissal or Stop. | Swift test waited five real seconds, answered by text and submitted another audio turn. Live Mac pass. The user confirmed the question stayed visible through the wait and the spoken title appeared once. History shows the reminder request at 13:55:41 and one successful AX title write at 13:56:09. A separate later dictation stopped on dictation_focus without writing. The subsequent new reminder command reused the text successfully. |
| 8 | Existing live progress, text bubbles, answer card and History. | Demo completed five planned steps. Visual readability in daily apps untested. |
| 9 | Existing Guide, drawings, highlights and teaching tools. | Automated drawing and Guide coverage. No live drawing inspection. |
| 10 | Local named colors for bubbles and questions, contrast correction, saved preference and reset. | Spoken transcript and typed socket tests, palette and protocol checks. Visual inspection pending. |
| 11 | Speed spaces actions. Pointer speed interpolates eligible Drive moves, excluding held input, Private targets and Reduce Motion. Fast skips interpolation. | Path tests passed. No manual comparison of physical cursor speeds. |
| 12 | Live transports audio and sampled screen observations. Text can join the same stream. | Fake backend and duplex tests. No hosted Live session. |
| 13 | Live can accept tools during streaming. Standard speech waits for a complete utterance to avoid acting on a partial request. | No guarantee of action before speech ends. No measured provider overlap. |
| 14 | Existing provider/model choices and action timing. No Skydive inference levels, usage meter or benchmark claim. | Local shortcut tests passed. No paid latency comparison. |
| 15 | Preserve action gate. Check common credential patterns in standard replies before dispatch and redact outgoing Live transcript text. | Synthetic credential and gate tests passed. This cannot screen arbitrary unsafe prose or audio already streamed by a provider. |
| 16 | Existing approval flow remains independent of clarification. | Automated pending-confirmation and cancellation coverage. No real destructive action attempted. |
| 17 | Discard completed fallback audio on task activation, terminal audio error or Stop. Preserve existing local voice choice. | Buffer and privacy tests passed. History contains text and steps. No provider retention audit. |
| 18 | Standalone macOS build. ChatGPT desktop integration and Windows rollout remain outside this branch. | Signed startup and local Demo worked. No Windows or subscription testing. |

### Boundaries

The [announcement](https://openai.com/index/meet-skydive/) describes a proprietary continuous desktop video and audio-token model, a time-aware inference stack, specialized safety systems and measured speedups. Freefall has access to provider APIs and a local desktop executor. Live depends on the backend's frame rate, image limits, turn detection, tool support and text support. The selected local speech setting prevents sending the microphone stream to hosted Live. No setting was changed to enable that. The app and websites still determine when a target becomes usable.

Default and Fastest service speeds, different listening and acting costs, shared ChatGPT/Codex quotas, Pro tiers, Business Premium eligibility, regional exceptions and Windows availability are OpenAI service policies. This checkout has no Skydive billing, entitlement, or model endpoint. A Freefall action delay does not control inference speed.

Idle wake processing is local. Standard accepted turns use configured transcription and planning. The planner may see desktop frames, app state and request text. History and optional Memory can retain text locally. Diagnostic recording or explicit image exports and third-party provider retention policies preclude an unconditional no-storage guarantee. Do not assume retention is limited to safety-flagged sessions.

### Test record

Swift Testing reported 718 tests in 74 suites, six marked skipped (Keychain, real provider, visual search and capture/target fixtures). The selected Python suites passed 378 tests. Swift lint, Ruff, signature verification and the isolated signed app self-test passed. System Events refused assistive access to the automation process. Freefall's own permissions remained enabled. No additional permissions were granted to test tools.
