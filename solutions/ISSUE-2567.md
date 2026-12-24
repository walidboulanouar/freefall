# ISSUE-2567: macOS: History sidebar clips section headers and row icons on the left edge

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2567
- **Status:** needs-platform

## Summary

In the History window on macOS 15, the left edge of the sidebar is clipped:

- The day section headers (`Today`, `Yesterday`, `Earlier`) are pushed against or cut off at the left window border (`Yesterday` and `Earlier` lose part of their first letter).
- The leading status icon (`StepGlyph`) on every task row is sliced in half at the left edge.
- The blue selection highlight has normal padding and rounded corners on the right, but is cut off flush against the left edge.
- Additionally, the sidebar search bar configured with `.searchable(text: $query, placement: .sidebar, prompt: "Search tasks")` is not visible in the window.

**Environment**
- Freefall: 0.3.0
- macOS: 15.7.9 (24G830), …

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
