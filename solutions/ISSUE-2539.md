# ISSUE-2539: macOS: typing text with a space is denied in a focused Safari web field over MCP

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2539
- **Status:** needs-platform

## Summary


In Drive mode over MCP, `type` refuses any text with a space in a Safari web field, even when that field has focus. Text without a space goes into the same field without a problem.

```
type "two words" (denied: the focused element is unknown (not confirmed))
```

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
