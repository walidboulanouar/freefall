# ISSUE-3003: Windows preview v0.3.0: commands return ok=true but nothing is typed

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/3003
- **Status:** needs-platform

## Summary

Windows 64-bit, PowerShell 5.1, Freefall v0.3.0 MSI (SHA-256 verified),
default model `openrouter:anthropic/claude-haiku-5.5`: every command
comes back `ok=true` but nothing is typed. Calculator shows 0 after
nine commands, Notepad stays empty after `type test 123` (even with the
window clicked during an 8-second delay). One first-run run also showed
`IO error, os error 10053`.

## Findings

The report is exactly the shape of a Windows input-injection problem:
the brain sends the line, the backend answers `ok`, but SendInput never
lands in the target window — focus, the input hook's `OUR_TAG`
filtering, or the preview build's injection path would all produce this.
`os error 10053` (WSAECONNABORTED) on the first run hints at a dropped
connection as well, which could explain the ok-without-effect pattern if
the reply is read from a different exchange than the one executed.
None of it can be reproduced or verified from this sweep: there is no
Windows machine here, and the report gives no `brain.log`, so which of
those layers fails is unknown. Nothing in the shared Python side
contradicts the report.

## Status: needs-platform

Reproduction, diagnosis and verification all need a Windows 11/10
machine with the MSI build.

## Next

On Windows: retry on current `main` (0.3.1 fixed several preview
issues) with `log_sessions = true`, and capture the `brain.log` around
one failed `type` — specifically whether the executor reports the
keystrokes as sent, what the focus read returns just before, and where
the10053 appears in the connection timeline. With that log the fix
should be small; if `main` already behaves, the answer is an upgrade
from the v0.3.0 MSI.

## Response draft

Thanks — this needs a Windows run to reproduce and verify, which this
sweep does not have. Two things would pin it down: retry on current
main (0.3.1 fixed a number of preview issues — the v0.3.0 MSI may
already be fixed), and if it still happens, run one failing `type` with
`log_sessions = true` and send the `brain.log` tail — we need to see
whether the executor thinks the keys were sent, what focus reported
just before, and where the `os error 10053` sits in the timeline.
