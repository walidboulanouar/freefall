# ISSUE-2809: Windows preview v0.3.0: "type hello" returns ok=true but types nothing

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2809
- **Status:** needs-platform

## Summary

Command:
freefall-windows --mode background --private Notepad --text "type hello"

Output: c_000000000001 ok=true
Expected: "hello" appears in Notepad
Actual: nothing is typed
Also tried: Character Map (same result), restarting the PC
Version: 0.3.0, installed from the release MSI (SHA-256 verified)
Brain: freefall-brain --provider ollama:qwen2.5vl:7b --decider local
Windows: 26H2 (OS Build 26300.10251)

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
