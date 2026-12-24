# Issue #2900 — Gemini-only setup disables push-to-talk and falls back to offline decider when OPENAI_API_KEY is unset

- Upstream: https://github.com/walidboulanouar/freefall/issues/2900
- Status: **fixed on this branch**

## Verdict

On a Gemini-only setup (Gemini as the planner, its key set, no
OpenAI key), `serve_notes` found the default `openai:` speech model
and checker without keys, switched speech off (push-to-talk dead,
note only in `brain.log`) and fell back to the offline checker —
even though Gemini offers both.

## Fix

`src/freefall/cli.py`, `serve_notes`: two new fallbacks mirroring the
existing DeepSeek branch, each only when the planner is Gemini and
has its key:

- speech-to-text without a key → `gemini:gemini-3.5-flash-lite`
  (push to talk stays alive);
- the OpenAI safety checker without a key → `gemini-decision`.

Without Gemini as the planner nothing changes hands: voice goes off
and the checker goes offline, as before.

## Test

`tests/test_firstrun.py`:
`test_serve_uses_gemini_for_voice_and_the_checker_when_gemini_is_the_planner`
asserts both fallbacks with only `GEMINI_API_KEY` set, and that a
non-Gemini planner still gets `stt=off` / `decider=local`.

## Response draft

Fixed: with Gemini as the planner, a missing speech-to-text key now
falls back to `gemini:gemini-3.5-flash-lite` (push to talk stays on)
and the missing OpenAI checker falls back to `gemini-decision`
instead of the offline checker; other setups behave exactly as
before. Test:
`test_serve_uses_gemini_for_voice_and_the_checker_when_gemini_is_the_planner`.
