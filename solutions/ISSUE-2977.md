# ISSUE-2977: macOS Background: Cancel and Escape do nothing in Safari's file window, but return ok

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2977
- **Status:** needs-platform

## Summary

In Background mode on macOS, clicking "Choose File" on a web page in
Safari opens the file window, but after that Cancel and Escape do
nothing; every step still comes back `ok`. Environment: Freefall 0.3.0
release app, driven over MCP, macOS 27, Safari.

## Findings

The behaviour lives entirely in the macOS/Safari client stack (app
dialog handling and the release build): this sweep runs on Linux with no
macOS machine, VM or cross-built runtime, so it cannot reproduce the
dialog or verify a fix. Nothing in the shared Python side contradicts
the report.

## Status: needs-platform

Reproduction and verification both need macOS with Safari.

## Next

On macOS: reproduce on current main, capture `brain.log` around the
Cancel/Escape steps (which action is issued, what the client reports),
and check whether the file window is a separate window the focus logic
never sees. With that log the fix should be small.

## Response draft

Thanks — this needs a macOS/Safari run to reproduce and verify, which
this sweep does not have. If you can retry on current main with
`log_sessions = true` and paste the `brain.log` tail around the Cancel
and Escape steps, that should pin down whether the dialog window is
invisible to the focus logic.
