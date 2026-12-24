# ISSUE-2903: macOS app: expose gemini-computer-use provider in Settings > Models

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2903
- **Status:** needs-platform

## Summary


In the macOS app (`app/Sources/FreefallCore/BrainLaunch.swift:43-60`, rendered in `app/Sources/FreefallApp/SettingsView.swift:181`), `BrainLaunch.providers` only lists:

```swift
Provider(name: "Gemini", vendor: "gemini", keyAccount: "GEMINI_API_KEY",
         defaultModel: "gemini-3.1-flash-lite", keyHint: "aistudio.google.com/apikey")
```

However, the Python brain already implements `gemini-computer-use:<model>` (`src/freefall/providers/gemini_computer_use.py`, default `gemini-4-neon`), and `app/Sources/FreefallCore/Disclosure.swift:16` already recognizes `"gemini-computer-use"` as Google.

### Impact

macOS app users who want to use Google's native Computer Use tool …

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
