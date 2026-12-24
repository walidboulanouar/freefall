# ISSUE-2704: macOS: Device Hub returns pid=-1, private capture fails and background clicks report false success

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2704
- **Status:** needs-platform

## Summary


Freefall 0.3.0 built from 67d3757, macOS 27, Xcode 27 Device Hub (`com.apple.dt.Devices`). Screen Recording and Accessibility are enabled.

## Findings

The behaviour lives on Windows (the report's own environment), in the
client/capture layer this sweep cannot run: this sandbox is Linux
without a Windows machine, VM or cross-built runtime, so the report
cannot be reproduced and a fix cannot be verified against the real
stack. Nothing in the shared Python side contradicts the report.

## Status: needs-platform

No Windows environment here — reproduction and verification both need
one.

## Next

On Windows: reproduce on current main with `log_sessions = true`, and
send the `brain.log` tail around the failure plus the exact build
(version or commit). With that in hand the fix is straightforward to
land and verify.

## Response draft

Thanks for the detailed report. Reproducing and verifying this needs
a Windows machine, which this sweep does not have — the shared
Python side shows nothing contradicting what you saw. If you can
retry on current main with `log_sessions = true` and paste the
`brain.log` tail (plus your exact build), that is enough to pin it
down and land a fix.
