# ISSUE-2671: Accessibility check fails intermittently with per-app control; screen not sent

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2671
- **Status:** needs-platform

## Summary

Freefall.app intermittently shows "Freefall needs Accessibility access to hide
password fields, so no screen is sent..." even though `freefall doctor` reports
Freefall.app's Screen Recording and Accessibility as ok.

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
