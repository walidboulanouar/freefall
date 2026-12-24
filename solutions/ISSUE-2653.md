# ISSUE-2653: Live switches off again after restart

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2653
- **Status:** needs-platform

## Summary

Live turned off again after quitting and reopening Freefall. The cause is unknown. The report below was copied afterward, with Background mode and a local model selected, so it may not capture the Live failure itself.

```
Freefall report (no keys, no request text, no screen content)

App: 0.3.0
macOS: Version 27.3 (Build 26C62)
Mac: MacBookPro17,1
Mode: background, capture: screen
Model: Local / qwen3-vl:4b-instruct, key: not-needed
Brain: connected at ws://127.0.0.1:8766/v1/session
Screen Recording: preflight on, frames seen yes
Accessibility: on
Microphone: allowed
Last task: done, background mode, 1 steps, 1.2 s
Last problem: Freefall is connected to the brain again. A task that was …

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
