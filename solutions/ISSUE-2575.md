# ISSUE-2575: macOS: capture turns on AXManualAccessibility in the Electron app in front and leaves it on for the whole session

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2575
- **Status:** needs-platform

## Summary


While a session captures the screen, Freefall switches on Chromium's accessibility tree (`AXManualAccessibility`) in whichever app is in front, as long as that app is built on Electron or is a Chromium browser. The user is not asked and not told, and the flag stays on until the session closes or Freefall quits.

In `app/Sources/FreefallClient/SecureFieldMask.swift`:

- `probeFocused`, which runs for each frame, calls `enableManualAccessibility(pid: front)` with the frontmost app's pid.
- `enableManualAccessibility` sets the attribute to true for an app that has `Contents/Frameworks/Electron Framework.framework` (or a Chromium browser's bundle id) and records the process in …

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
