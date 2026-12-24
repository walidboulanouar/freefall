# Issue #2902 — GeminiTranscription does not minimize thinking or apply output_budget, risking latency and MAX_TOKENS truncation

- Upstream: https://github.com/walidboulanouar/freefall/issues/2902
- Status: **fixed on this branch**

## Verdict

`GeminiTranscription` sent a flat `maxOutputTokens: 256` with no
`thinkingConfig`. Gemini Flash models think by default and count
thinking against that budget, so a transcript could come back all
thought and no text.

## Fix

`src/freefall/audio/stt.py`, `GeminiTranscription.transcribe`: the
payload now uses the same helpers as every other Gemini call:

```python
thinking = default_thinking(self.model)
generation = {"temperature": 0.0, "maxOutputTokens": output_budget(256, thinking)}
if thinking:
    generation["thinkingConfig"] = thinking
```

So the model is told its thinking level (minimal for Flash) and the
budget matches the app's rule wherever thinking is not suppressed.

## Test

`tests/test_voice_local.py`:
`test_gemini_transcription_sets_thinking_and_budgets_for_it` stubs
the HTTP client, runs a transcription and asserts `thinkingConfig`
and `maxOutputTokens == output_budget(256, thinking)`.

## Response draft

Fixed: Gemini speech-to-text now sends `thinkingConfig` from
`default_thinking` and budgets the output with `output_budget(256, …)`,
the same rule every other Gemini call uses, so thinking cannot eat
the transcript. Test:
`test_gemini_transcription_sets_thinking_and_budgets_for_it`.
