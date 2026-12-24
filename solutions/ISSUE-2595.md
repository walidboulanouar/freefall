# ISSUE-2595: macOS: Freefall cannot enter metadata into Adobe Lightroom in Background or Drive mode

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2595
- **Status:** needs-platform

## Summary

- iMac 24-inch (2021)
- Apple M1, 8 GB RAM
- macOS Golden Gate 27.2.1
- Codex CLI v0.179.0
- ChatGPT as the selected agent
- Adobe Lightroom (cloud desktop application, not Lightroom Classic)

### Steps to reproduce
1. Open an image in Adobe Lightroom.
2. Select Adobe Lightroom in Freefall's private mode.
3. Display the metadata panel with an empty Title field.
4. Ask Freefall to enter a specific title into that field.
5. Test both Background and Drive modes.

### Expected behavior
Freefall should enter the requested text into the Lightroom Title field without modifying any other metadata.

### Actual behavior
Freefall appears to perform mouse actions, but the Title field remains empty. …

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
