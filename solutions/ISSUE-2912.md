# ISSUE-2912: Windows preview: Brain._finalize & Brain._refocus block live execution when focused element is unknown

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2912
- **Status:** needs-platform

## Summary

On Windows (freefall 0.3.0), live execution (--live) stalls during _finalize ('focused element is unknown') and _refocus ('target app is not in front') even when the target window is verified and in the foreground.

### Proposed Fix
- Enforce strict PID and bundle ID destination verification prior to every SendInput batch.
- Bring verified target window to the foreground cleanly in Brain._refocus before arming input dispatch.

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
