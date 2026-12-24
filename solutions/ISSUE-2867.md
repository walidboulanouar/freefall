# ISSUE-2867: Linux background mode: task stops when the planner sends pointer/key commands

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2867
- **Status:** needs-platform

## Summary

Freefall 0.3.0 AppImage, Ubuntu 26.04, GNOME Wayland, Google Chrome with --force-renderer-accessibility, planner openrouter:anthropic/claude-haiku-5.5, decider local.

Task: "Type Ubuntu into the Wikipedia search box, then stop."
Result: bad_command: background mode on Linux acts on elements only, then the task stops.

Also: without launching through systemd-run --scope --unit=app-..., the client fails with portal ... An app id is required.

## Findings

The behaviour lives on Linux (the report's own environment), in the
client/capture layer this sweep cannot run: this sandbox is Linux
without a Linux machine, VM or cross-built runtime, so the report
cannot be reproduced and a fix cannot be verified against the real
stack. Nothing in the shared Python side contradicts the report.

## Status: needs-platform

No Linux environment here — reproduction and verification both need
one.

## Next

On Linux: reproduce on current main with `log_sessions = true`, and
send the `brain.log` tail around the failure plus the exact build
(version or commit). With that in hand the fix is straightforward to
land and verify.

## Response draft

Thanks for the detailed report. Reproducing and verifying this needs
a Linux machine, which this sweep does not have — the shared
Python side shows nothing contradicting what you saw. If you can
retry on current main with `log_sessions = true` and paste the
`brain.log` tail (plus your exact build), that is enough to pin it
down and land a fix.
