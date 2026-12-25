# macOS voice timing, December 22, 2026

The starting branch was the conversation prototype before latency tuning. Its upstream base was 67d3757. Both used the same local Whisper Small implementation. The installed app uses ChatGPT plan, Background, Whisper Small and the local safety checker. The replay below does not send audio or screenshots to the planner.

## Where the time went

On the starting branch, the last user-confirmed Drop sequence in History had the following intervals. History starts at task activation, after recognition. It ends at task completion, sometimes after the visible effect. A step's action time measures the client's work, including resolution and posting. It does not measure display refresh.

| Request | Task duration | Selected client step | Result |
|---|---:|---:|---|
| Open Google Chrome | 66 ms | workspace 59 ms | done |
| Open a new tab | 12,213 ms | PID keys 172 ms | done after another Chrome open and planner turns |
| Click the Chrome menu button | 7,870 ms | AX press 665 ms | done |
| Open my Offers folder | 3,081 ms | workspace 3,079 ms | done |
| Open Fidelity | 1,056 ms | workspace 1,051 ms | done |

An additional explicit tab request timed out after 20,386 ms during provider routing. A subsequent request took 13,557 ms. One editor write took 261 ms and a separate attempt without editable focus stopped in 30 ms. This is a small historical sample. A completed task alone cannot establish a first-attempt voice success rate.

## Controlled local replay

Seven audio clips synthesized with macOS say, mono PCM16 at 24 kHz. A first sequential pass used the same recordings through upstream and the starting branch. A second paired pass alternated order, loading both versions of the actual ONNX recognizer before measuring. The old model uses four CPU threads, the new one up to six. Inputs were trimmed to 40 ms boundaries and padded for the expected endpoint. The paired pass ran during other tests, so absolute times include machine load. Each cell is one observation in milliseconds.

| Spoken request | Upstream and starting branch STT, paired | Updated STT, paired | Drop quiet budget before → after |
|---|---:|---:|---:|
| Open Google Chrome | 2560 | 2526 | 560 → 440 |
| Open a new tab | 3061 | 2500 | 560 → 440 |
| Click the Chrome menu button | 4479 | 3711 | 560 → 440 |
| Write that I have a dentist appointment tomorrow at 10 AM | 5052 | 4348 | 560 → 560 |
| Open my Offers folder | 4368 | 3571 | 560 → 440 |
| Open Fidelity | 3824 | 3482 | 560 → 440 |
| Open a new tab in Google Chrome | 4530 | 3934 | 560 → 440 |

Paired mean STT was 3982 → 3439 ms. Both folder clips in this paired pass retained the old padding of 560 ms. The final endpoint rule also covers those two phrases. Sequential warm-model medians were 2517 ms upstream, 2186 ms starting branch, 2276 ms updated. The sequential results illustrate why repeated, interleaved measurements matter. All three passes preserved the intended words on 7/7 clips allowing punctuation and capitalization. A synthetic transcript pass is not an end-to-end task success.

The Drop's endpoint budget assumes Apple has provided a usable partial. It does not include audio-device or recognition callbacks. Ctrl+Space ends on key release and may overlap some transcription with the hold. It has no automatic silence deadline. Upstream has no Drop. Silence at release, late partials and active playback can all change the real timing.

In the fixture with Finder in front and Chrome the current Background keyboard destination, local routing covered 3/7 requests upstream, 4/7 on the starting branch and 6/7 after the change. These counts include the three open commands. The branch adds literal dictation. The update adds both Chrome tab wordings. The visible menu button still needs grounding by the planner. Routing time was under 2 ms per local match in the sequential runs, excluding safety and dispatch. The socket test verifies one gated cmd+t and one acknowledgement. Stale targets abort without retrying.

A separate Swift harness called ApplicationNames.installed on this Mac for Offers, Fidelity, Offers and Fidelity. Repeated scan times were 3704, 3711 and 3019 ms before and 31, 28 and 37 ms after. Both implementations found no conflicting application. Cold scans took 10.01 and 3.92 seconds respectively under varying load. The first scan still reads translations. These are resolver timings only, not Finder completion times.

## Transcript to dispatch

Median milliseconds from calling Session.listen with a finished transcript through the local gate to receiving the first command on a test WebSocket. Five trials per numeric cell on macOS, Background, Finder reported in front, ChatGPT plan configured, local checker, provider/network disabled, fixture frame and simulated acknowledgement. Only the updated client provides the verified current Chrome keyboard target. Planner-dependent cases were excluded from this isolated timing.

| Request | Upstream | Prototype | Updated |
|---|---:|---:|---:|
| Chrome | 4.5 | 6.6 | 4.1 |
| New tab | planner | planner | 3.0 |
| Offers | 4.7 | 3.0 | 4.0 |
| Fidelity | 3.6 | 3.4 | 3.0 |
| New tab in Google Chrome | planner | planner | 2.6 |

All 25 updated dispatches produced the expected first command. The three shared open requests produced 15/15 expected first commands in each baseline. This measures delivery to the client. It does not prove the application accepted the action. The full keyboard and Drop comparison requires real speech, the provider and real foreground state.

## Rechecking real speech

Quit Freefall and run the following from the checkout for a single diagnostic launch.

```sh
open app/build/Freefall.app --args -FreefallVoiceTiming YES
grep 'voice timing:' ~/Library/Logs/Freefall/brain.log
```

The diagnostic emits two durations for nonempty recognized turns. It estimates trailing silence from the last consecutive quiet 40 ms PCM blocks, and measures remaining STT wait at audio end. The diagnostic itself records no audio or transcript. History has normal task text and action timings. Quit and use make open to return to defaults.

Use the Drop once for Chrome, new tab and visible menu button. Dismiss the menu, then test the two folders in a conversation and date/time dictation in a blank editor. Repeat with separate Ctrl+Space holds. Verify the visible target and count each attempt once, including misses. Run the same provider and mode on the upstream checkout for the keyboard comparison. Check Stop and cancel a review without posting the proposed action. Never infer a physical success from a fixture acknowledgement.

## Live comparison after latency tuning, before the keyboard context correction

The user reported first-attempt success through the Drop. History confirms the five matching tasks below completed in one attempt through the Drop (5/5) and four through separate Ctrl+Space holds (4/5). Times in seconds are from task start to completion in History. They exclude endpoint detection and transcription. The diagnostic launch was no longer running and the log contains no speech timing records for these attempts.

| Task | Drop | Ctrl+Space |
|---|---:|---:|
| Open Chrome | 0.07 | 0.09 |
| Open a new tab | 0.26 | 6.87 |
| Click the Chrome menu button | 6.22 | 6.34 |
| Open Offers | 2.32 | 0.15 |
| Open Fidelity | 0.09 | failed twice, 0.11 each |

The keyboard tab request reopened Chrome before pressing the shortcut. The Drop pressed the shortcut directly. Both failed Fidelity transcripts contained the correct name. The keyboard path had lost the previous folder. The folder lookup cache also makes a second lookup cheaper, regardless of input method.

An additional combined keyboard request to open Reminders and write a June 5 appointment stopped after 12.42 s. History shows an open and Cmd+N, with no title write. A later standalone dictation completed with one AX insertion in 0.26 s. Those two requests differ, so they are excluded from the matched set.

The follow-up change retains keyboard context for 90 seconds after a successful workspace open and handles explicit open-and-dictate requests through the checked Reminders path. These fixes need a fresh physical keyboard trial. The table records the original failures.
