# ISSUE-2538: Windows 10 22H2: background mode stops at capture — "window item: 参数错误 (0x80070057)" before any command

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2538
- **Status:** needs-platform

## Summary


- Freefall **v0.3.0** (`Freefall-windows-x64.msi`, preview), SHA-256 verified against the release
- **Windows 10 Pro 22H2, build 19045** (not Windows 11 — the related reports so far are Win11)
- Brain: bundled Python 3.13.17
- Planner: `openai-compatible` (local OpenAI-compatible gateway, vision-capable model)
- Targets tried: **Notepad (classic Win32)** and **charmap.exe (Character Map, classic Win32 dialog with a standard Edit control)**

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
