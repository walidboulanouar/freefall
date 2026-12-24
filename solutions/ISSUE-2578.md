# ISSUE-2578: ChatGPT plan with "Cloud" speech recognition: push to talk is off, and nothing says so before the talk key is held

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2578
- **Status:** needs-platform

## Summary


With the ChatGPT plan as the agent (so no API key) and Speech recognition set to "Cloud", push to talk is off, and nothing in the app says so before the talk key is held.

The brain starts without `--stt`, picks `openai:gpt-4o-mini-transcribe` for the cloud, finds no OpenAI key and switches speech off. It says so in `brain.log` only:

```
note: speech-to-text openai:gpt-4o-mini-transcribe has no key, so push to talk is off until you pick a speech model on this computer or give it its key
```

The Voice page offers "Cloud" with "Use" as in any other setup, and `readiness.json` lists no problem: its problems are `model-key` and `talk-shortcut`, and with the ChatGPT plan the model needs no …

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
