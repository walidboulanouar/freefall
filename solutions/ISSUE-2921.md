# ISSUE-2921: Windows client returns no_frame_mapping on mouse and keyboard actions

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2921
- **Status:** needs-platform

## Summary


- Freefall 0.3.0 (Windows preview, installed in `D:\Games\No Games\Freefall`)
- Windows 11
- Planner: local Ollama model `ollama:qwen3-vl:4b-nothink` (a derived model from `qwen3-vl:4b-instruct` with `RENDERER`/`PARSER qwen3-vl-instruct`, so it does not think)
- Decider: local
- Brain: local, `ws://127.0.0.1:8765/v1/session`
- The full screen is shared (display 1). The client prints `Freefall is sharing your full screen (display 1) with the brain at ws://127.0.0.1:8765/v1/session`, and the brain is verified.

### What happens

Simple commands work: `say` and `open` run and return `ok=true`.
Mouse and keyboard commands fail with `no_frame_mapping`.

### Steps to reproduce

1. Start Freefall …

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
