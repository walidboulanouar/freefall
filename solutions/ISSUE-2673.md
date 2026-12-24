# ISSUE-2673: macOS Background: a scroll posted to the app's process never moves the page (Safari, TextEdit, Chrome); an Accessibility scroll does

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2673
- **Status:** needs-platform

## Summary


In Background mode on macOS, `scroll` never moves anything here, in any app I tried. The scroll is sent with `postToPid` ([`EventPoster.swift#L148`](https://github.com/walidboulanouar/freefall/blob/67d375713405aab12cea4bc5eadab121d822af71/app/Sources/FreefallClient/EventPoster.swift#L148)), and the client reports it as sent (`pid-events`). Since 7b05b12 the instant path then says "nothing on screen moved". That message is now correct, but the scroll itself still cannot work.

Clicks, typing and single keys already try Accessibility first in Background …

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
