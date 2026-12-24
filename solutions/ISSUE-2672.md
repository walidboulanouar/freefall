# ISSUE-2672: macOS 26.2: Freefall 0.3.0 crashes (SIGABRT) in NSDisplayCycle via NSHostingView.invalidateSafeAreaInsets() -> _postWindowNeedsUpdateConstraints

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2672
- **Status:** needs-platform

## Summary

- **Freefall version:** `0.3.0` (build `1`, `ai.freefall.app`)
- **macOS version:** `macOS 26.2 (25C56)`
- **Architecture:** Apple Silicon (`arm64`)
- **Mode:** `Drive` (also observed with UI popups/floating status updates)

### Description
Freefall repeatedly crashes with `EXC_CRASH (SIGABRT)` during task execution / UI updates on macOS 26.2. Looking at three consecutive `.ips` crash reports, all three fail on `com.apple.main-thread` with the exact same AppKit + SwiftUI layout cycle exception:

`NSWindow` triggers `layoutIfNeeded` → `_changeWindowFrameFromConstraintsIfNecessary` → `NSHostingView.invalidateSafeAreaInsets()` / `invalidateSafeAreaCornerInsets()` → …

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
