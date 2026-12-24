# ISSUE-2909: Freefall 0.3.0 app session remains offline while local service responds

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2909
- **Status:** needs-platform

## Summary

On macOS, Freefall 0.3.0’s app session remains offline even though its local background service responds.

**Observed**

- The app session initially returned a valid task list.
- During a later test, Freefall held the screen feed because it could not verify whether the focused field was a password field. The app session then disconnected.
- After restarting Freefall, the session remained offline.
- I reinstalled the official, checksum-verified 0.3.0 release. The app and bundled background process started, and the local WebSocket responded to a ping, but the local control endpoint still reported the app session offline.
- No AI request was submitted, and I didn’t change settings or …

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
