# Which frame did “this” refer to?

Imagine asking “What does **this** mean?” while looking at Lisbon, then glancing at Oslo before finishing the sentence. The newest frame would put the ring on Oslo. This experiment looks up the region at the reference time instead. A comparison can return both regions in order.

![Synthetic replay of two weather cards with the first ring around Lisbon’s 24 degrees and the second around Oslo’s 11 degrees](../assets/freefall-gaze-demo.png)

## Try it on macOS

Use macOS 14 or later and Swift 6 with the Command Line Tools or Xcode. Run from the repository root. No API key, external eye tracker or downloaded model is needed.

```sh
app/scripts/gaze-demo.sh --replay
app/scripts/gaze-demo.sh
```

The first command prints the four cases below without opening a window. The second opens the same replay in a separate app. Pick a scenario to inspect its frame numbers. The card content is synthetic. Word times are supplied by the example and no speech recognition runs.

| Scenario | Reference time | Expected output |
| --- | --- | --- |
| This | 1.05 s | #11, Lisbon, even though the look arrives at 1.20 s |
| These two | 1.65 s | #11, then #12 |
| Previous | 1.65 s | #11, the distinct region before Oslo |
| Tracking lost | 1.65 s | No hint |

**Optional camera trial.** Put the demo on the laptop screen. Select **Start camera**, grant video access and look at each dot in turn. Keep the screen angle and your posture roughly fixed. After nine dots, look at a temperature and press **Space** where you would say “this”. Shift to the other card. The demo waits up to 420 ms for late samples and shows the earlier estimate with its timestamps. Space resumes. Esc or **Stop camera** ends the trial. Moving the window, losing focus or closing it also ends camera use. Start again to recalibrate.

The camera trial uses a 10 Hz clock for the synthetic stage. Its numbers identify stage ticks, never screenshots of your desktop. The ring estimates a region. Head movement, camera placement, lighting, eyelids and nearby targets can all cause visible errors. A missing hint is a reason to ask for clarification. No accuracy or latency target is claimed.

## Where it plugs in

`FreefallGaze` is a Swift package target. The normal app and CLI do not link it. An opt-in host can use its own normalized tracker, the local camera, or the deterministic replay. The temporal join does not depend on the eye model.

```text
Built-in camera → one face → two eye patches → nine-point fit ─┐
Freefall frame callback → sequence, capture time, mapping ─────┼→ GazeTimeline → zero, one or two hints
Space or supplied word time → intent and time ─────────────────┘
```

1. [GazeCamera](../app/Sources/FreefallGaze/GazeCamera.swift) timestamps exposure before Vision runs. [EyeInput](../app/Sources/FreefallGaze/EyeInput.swift) measures pupil position and contrast using two small aligned patches. [Calibration](../app/Sources/FreefallGaze/Calibration.swift) takes a median after each transition and fits a regularized linear map from eye features to stage coordinates.
2. [GazeTimeline](../app/Sources/FreefallGaze/GazeTimeline.swift) uses the session clock for both streams. It groups three nearby samples spanning at least 60 ms, tolerating a little reading motion. It uses the latest eligible look at or before the word and the frame at or before that look. The demo limits sample delay to 420 ms, look age to 350 ms and frame skew to 220 ms. A second region must be more than one sixth of the long edge away and within 2.5 s before the word. These are tunable hypotheses.
3. The output is a frame sequence number, an estimated pixel in that frame, and two times. A host must use that exact frame or drop the hint. An explicit spoken target always takes priority. The demo has no provider, input injection, microphone, screen capture, network listener or persistent calibration.

### Minimal host example

Use a single queue and one opt-in full-display session. Keep the original events for detaching. Feed normalized top-left coordinates from the calibrated display. Use client session seconds throughout. In particular, never substitute transcript arrival time for the word time.

```swift
let original = session.events
let timeline = GazeTimeline(display: selectedDisplay)
session.events = timeline.observing(original)

// On a sample from a calibrated source, or nil on tracking loss
timeline.observe(point, captured: exposureTime, received: session.clock.now())

// When an estimate of the word time is available
let hints = timeline.resolve(.this, at: wordTime, now: session.clock.now())

// On detach, stop the source and discard all session state
camera.stop()
timeline.reset()
session.events = original
```

The adapter forwards the original callback unchanged. It ignores JPEG bytes and resets on a crop, app-window metadata, a missing capture time or display changes. The host must also reset on a hold, sharing change, interruption or session end and discard callbacks from the old source. Do not use this experiment for Private mode. Frame and fixation lookups are bounded to three seconds and 128 entries each. A delayed or sparse frame stream can yield no match. No hint authorizes an action or changes a safety decision.

## Optional local encoder and upstream terms

The research prototype tried [NVIDIA FAZE](https://github.com/NVlabs/few_shot_gaze) with the [demo](https://github.com/NVlabs/few_shot_gaze/blob/master/demo/README.md) DT-ED encoder and the 09 MAML head. It kept the weights fixed, used approximate 2D eye alignment and fitted a separate personal readout. This differs from the paper’s calibrated camera setup and adaptation procedure.

This contribution contains no NVIDIA source, weights or converted models. There is no automatic download. NVIDIA’s [license, sections 3.1–3.3](https://github.com/NVlabs/few_shot_gaze/blob/master/LICENSE) limits covered work and derivatives for ordinary users to noncommercial research or evaluation. Redistribution requires the original terms, full license and notices. Additional terms must preserve the use restriction and identify the relevant derivatives. Check the terms for any separately acquired weights as well. Freefall’s MIT license does not grant rights to third-party models.

If you already have an authorized, trusted local Core ML conversion, run `app/scripts/gaze-demo.sh --model /absolute/path/to/encoder.mlmodelc`. It must accept a float32 RGB tensor named `eyes`, shape 1 × 3 × 64 × 256, normalized to [−1, 1], and return nine values named `direction` (three direction components and six latent features). The adapter uses the first two components and the six features. It never mixes native and model features during a trial.

## Reproduce and extend

```sh
app/scripts/test.sh --filter GazeTests
```

The tests cover calibration, a synthetic image buffer, attachment and release, delayed input, different sampling rates, movement, ambiguous references and scope resets. No camera access is required. The [replay inputs](../app/Sources/GazeDemo/Replay.swift) are short enough to edit.

Useful follow-ups include measuring drift under natural head movement, testing word timestamps from a consented on-device recognizer and investigating nearby element ambiguity. [Issue #379](https://github.com/walidboulanouar/freefall/issues/379) describes the motivation. [PR #380](https://github.com/walidboulanouar/freefall/pull/380) explores Beam and UDP input with shared-image hints. A tracker could feed both experiments without bundling an eye model.
