# ISSUE-2555: Windows: freefall.cmd ignores run options, so the offline demo can't run

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2555
- **Status:** needs-platform

## Summary

**Environment**
- Windows preview, installed from the latest release MSI (client reports freefall/0.2)
- Installed to C:\Program Files\Freefall
- Windows PowerShell 5.1

**Steps**
1. Install the MSI. No API keys set.
2. Run the README's offline demo:
   `& "C:\Program Files\Freefall\freefall.cmd" run --provider fake:demo --decider local --text hi`

**Expected**
The offline demo runs with the fake provider and the task "hi", with no key needed.

**Actual**
- The launcher starts the brain and asks "What should Freefall do?", so `--text hi` is ignored.
- Typing hi, the brain still uses `openrouter:anthropic/claude-haiku-5.5`, so `--provider` and `--decider` are ignored too.
- It fails with: …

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
