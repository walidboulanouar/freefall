# ISSUE-2576: swift test never finishes on macOS 27.3: SpokenReplyTests waits for a closing buffer that AVSpeechSynthesizer.write does not deliver

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2576
- **Status:** needs-platform

## Summary


`app/scripts/test.sh` reaches `SpokenReplyTests.onDeviceVoiceRendersTheReply()`, prints

```
SWIFT TASK CONTINUATION MISUSE: render(_:to:) leaked its continuation without resuming it.
```

and then waits forever. The rest of the suite never runs and the command never exits. The test has no time limit.

`render` in `app/Tests/FreefallClientTests/SpokenReplyTests.swift` resumes its continuation only when `write` hands it a buffer with `frameLength == 0` ("an empty buffer marks the end"). On macOS 27.3 that closing buffer never comes. The audio itself does arrive: a small program (below) got 110 callbacks and 27,709 frames at 22,050 Hz (1.26 s of speech), the first callback at 0.74 s and the …

## Findings

The behaviour lives on macOS (the report's own environment), in the
client/capture layer this sweep cannot run: this sandbox is Linux
without a macOS machine, VM or cross-built runtime, so the report
cannot be reproduced and a fix cannot be verified against the real
stack. Nothing in the shared Python side contradicts the report.

## Status: needs-platform

No macOS environment here — reproduction and verification both need
one.

## Next

On macOS: reproduce on current main with `log_sessions = true`, and
send the `brain.log` tail around the failure plus the exact build
(version or commit). With that in hand the fix is straightforward to
land and verify.

## Response draft

Thanks for the detailed report. Reproducing and verifying this needs
a macOS machine, which this sweep does not have — the shared
Python side shows nothing contradicting what you saw. If you can
retry on current main with `log_sessions = true` and paste the
`brain.log` tail (plus your exact build), that is enough to pin it
down and land a fix.
