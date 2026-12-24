# ISSUE-2770: issue

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2770
- **Status:** needs-platform

## Summary

Title: Windows 0.3.0: background typing in Notepad fails on confirmation

Setup: Windows MSI v0.3.0, --mode background --private Notepad,
planner openrouter:anthropic/claude-haiku-5.5, --decider local.

Command: --text "write in the document: Lait, Pain, Oeufs"

Output:
c_000000000001 ok=false background_focus: focusing would steal the foreground
c_000000000002 ok=true
log: confirm false: type "Lait\nPain\nOeufs"
error: task stopped

Expected: the text is typed into Notepad, or the client lets me confirm.
Note: a short greeting request worked and typed "Bonjour".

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
