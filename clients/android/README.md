# Freefall for Android (preview)

The phone client for [Freefall](../../README.md): a Kotlin app that speaks the
v1 protocol (`protocol/freefall-protocol.v1.json`) to a Freefall brain running
on a computer on the same network. The phone streams its screen and voice; the
brain plans; the phone taps, types and draws.

The UI is English by design. **Voice follows your language**: the brain
transcribes what you say with its configured `stt_language` — set it to Hindi
and talk Hindi (see [Hindi voice](#hindi-voice)).

```
phone (this app)                      computer (brain)
  screen -> JPEG frames      ws://<pc>:8765/v1/session -> planner + safety gate
  mic   -> PCM16 24 kHz                                <- say / labels / asks
  taps  <- computer.commands  (dry-run / drive / guide)
```

## What it implements

| Protocol piece | On Android |
| --- | --- |
| `session.create` | `platform: "android"`, `input_backend: "accessibility"`, capabilities `ax.query`, `draw` |
| Frames | MediaProjection -> JPEG (max 1280 px wide) + `media.frame.meta`, 1 Hz and after every command |
| Voice | Push-to-talk: PCM16 24 kHz mono kind-2 frames, `input.audio.end` on release |
| `computer.commands` | tap / double / long-press (right click) / drag / scroll / type / press / hold / release / wait / copy / open-refusal, plus the full `draw` set on a system overlay |
| `ax.query` | active window flattened to elements in frame pixels (max 150) |
| `confirm.request` | system dialog with the brain's countdown; deny on timeout |
| `computer.input.nack` | the **Stop (Back)** button, or double-press Back while connected |
| `client.state` | held modifiers, pointer (display points), front app, focus, drive consent |
| speech fallback | when the brain answers `error … speech_fallback`, the phone transcribes on device (Hindi by default) and sends `input.text.append` with `spoken: true` |

Not implemented (and why): `ax.elements` element tables need one bound target
app — a phone's foreground app changes constantly, so the session has no
target and the planner works from the screenshot; `live` and `voice.out` are
not advertised; `open "Name"` is refused with `bad_command` (tap the app);
`background` mode is not offered (on one screen it would behave as `drive`).

## Build

No Gradle wrapper jar is committed; use Android Studio (Koala or newer) or a
local Gradle ≥ 8.9:

```sh
cd clients/android
gradle wrapper            # once, writes gradle/wrapper/gradle-wrapper.jar
./gradlew :app:assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

Android Studio: Open this folder, let it sync, press Run. The app targets SDK
35, min SDK 26.

## Pair with a brain

1. On the computer, start a brain that accepts connections from the LAN:

   ```sh
   freefall serve --host 0.0.0.0 --port 8765
   ```

   With `stt_language = "hi"` in `~/.freefall/config.toml` (or
   `FREEFALL_STT_LANGUAGE=hi`) the voice understands Hindi. Drive mode from
   the phone additionally needs `drive_allowed = true`
   (`FREEFALL_DRIVE_ALLOWED=true`): a client that did not start the brain may
   only control the phone when the brain's own config allows it.

2. On the phone (same Wi-Fi): enter `ws://<computer-lan-ip>:8765/v1/session`
   (the emulator uses `ws://10.0.2.2:8765/v1/session`), pick a mode, **Connect**.

3. Grant, once:
   - **Start screen capture** — the system screen-recording consent;
   - **Accessibility settings** — enable *Freefall accessibility* (gestures,
     typing, the `ax.query` tree);
   - **Keyboard settings** — enable the *Freefall keyboard* (keys: return,
     backspace, arrows; `type` works without it through the field's own
     accessibility action).

4. Hold **Hold to talk** and speak, or type a task and **Send**.

### Modes

| Mode | What posts |
| --- | --- |
| **Dry run** (default) | nothing: the brain plans, lines are acknowledged `via: dry-run` with the planned line |
| **Drive** | real taps, keys and text — tick the consent checkbox first |
| **Guide** | never acts: drawing, pointing and `say` only; acting lines answer `guide_mode: …` |

**Stop (Back)** (or double-press Back) sends `computer.input.nack` with
`scope: escape`, releasing anything held and ending the turn.

## Hindi voice

Voice-only, as scoped: the UI stays English, speech follows `stt_language`.

```toml
# ~/.freefall/config.toml
stt_language = "hi"
```

or `FREEFALL_STT_LANGUAGE=hi` in the environment that starts the brain.
Whisper and the cloud STT providers take the bare code (`hi`); the planner is
told *"the user speaks Hindi"* and answers `say` / labels in Hindi while
command words stay English. If the brain's STT fails, the phone's
speech-fallback recognizer runs in **Hindi (hi-IN)** by default (spinner on
the main screen chooses Hindi / English / auto).

## Safety, in short

- The safety gate lives in the brain (same rules as desktop): send, delete
  and payment combos ask, `confirm.request` shows a dialog on the phone.
- Dry run is the default; Drive needs the checkbox **and**
  `drive_allowed = true` on the brain.
- Frames and voice go only to the brain you point at; the brain listens on
  loopback unless you pass `--host` as above. Use a trusted network.

## Layout

```
app/src/main/java/org/freefall/android/
  Protocol.kt                   envelope + 13-byte media header, one clock
  BrainConnection.kt            OkHttp WebSocket
  SessionManager.kt             session state machine, client reports
  CommandExecutor.kt            one command line -> one CommandResult
  DrawOverlay.kt                the `draw` capability overlay
  ScreenCaptureService.kt       MediaProjection -> JPEG -> frames
  MicRecorder.kt                push-to-talk PCM16 24 kHz
  FreefallAccessibilityService.kt  tree + gestures + text
  FreefallIme.kt                key events an a11y service cannot inject
  MainActivity.kt               the English UI
```
