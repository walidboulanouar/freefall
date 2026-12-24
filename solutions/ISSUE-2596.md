# ISSUE-2596: Freefall 0.3.0 on macOS: Live does not type a spoken request in TextEdit

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2596
- **Status:** needs-platform

## Summary

Freefall 0.3.0 on macOS. Live connected with gemini-live-1 at 1 fps. Microphone was System default; language was Detect automatically.

Steps: Open a new blank TextEdit document. Enable Live and wait for Listening. Say: “Gõ KIỂM TRA vào trang TextEdit trống này, rồi dừng.” (Type KIỂM TRA into this blank TextEdit page, then stop.)

Expected: the text appears in TextEdit and the task stops.

Observed: roughly 5 seconds after the request, Live went through Working and Waiting for you, then returned to Listening. The document stayed blank and no new Live task appeared in Recent. A reply was heard, but its exact wording was not captured. A repeat also left the page blank.

Comparison with Live …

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
