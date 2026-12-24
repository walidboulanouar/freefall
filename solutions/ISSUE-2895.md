# ISSUE-2895: Windows 0.3.0: openai-compatible reasoning planner (GLM 5.3 Flash) returns no content on blank private windows; --private shares all windows of the process

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2895
- **Status:** needs-platform

## Summary


On Windows 11 (source build, main `e96ce3e`), an `openai-compatible` planner that is a reasoning
model (GLM 5.3 Flash, served via an OpenAI-compatible chat/completions endpoint) reliably ends a
Background/Private task with `the planner returned no text` when the captured private window has
no meaningful content. The same task completes when the window has text. Raising `max_tokens` did
not change the failure.

Separate observation from the same runs: `--private notepad` shares **every** window of the
process — a restored Notepad 11 tab holding an unrelated markdown file was captured and described
by the model along with the target tab.

### Environment

- Client: `freefall-windows.exe`, …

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
