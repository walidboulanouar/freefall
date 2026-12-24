# ISSUE-2608: Linux (KDE Wayland): ScreenCast permission dialog repeats every run because restore_token/persist_mode is never used

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2608
- **Status:** needs-platform

## Summary


On Linux + KDE Plasma Wayland, the ScreenCast permission dialog appears on **every** run of the Freefall client, even after the user checks "allow without asking next time" and clicks Share. The consent is never persisted because the app never requests portal persistence (`persist_mode`) and never reuses the `restore_token` returned by `Start`.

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
