# Issue #2971 — Claude 5 models can use the whole 600-token budget on thinking and return no commands

- Upstream: https://github.com/walidboulanouar/freefall/issues/2971
- Status: **fixed on this branch**

## Verdict

Claude 5 models think unless the request turns it off, and Anthropic
counts thinking against `max_tokens`. Freefall sends `max_tokens: 600`
and never set `thinking`, so a planner turn could spend the whole budget
on thinking and return no commands — the task stops with "the planner
returned no text". Gemini and OpenRouter already add headroom
(`THINKING_HEADROOM`, `REASONING_HEADROOM`); `anthropic.py` never did.
Every caller shares the same payload (bench ping at 20 tokens, the live
click resolver at 200, the decider at 800), so all of them starved alike.

## Fix

`src/freefall/providers/anthropic.py`: `THINKING_HEADROOM = 2048` is
added to `max_tokens` in `build_payload` for Claude 5+ (major version 5
or above in the model name), so every caller gets the room. Claude 3.x
and 4.x only think when asked and keep their exact budget:

```python
budget = max_tokens + (THINKING_HEADROOM if _thinks_by_default(model) else 0)
payload = {"model": model, "max_tokens": budget, "messages": convo, "stream": True}
```

## Test

`tests/test_anthropic_thinking_headroom.py`: `claude-haiku-5-5`,
`claude-opus-5-5` and `claude-sonnet-5-6` get +2048;
`claude-3-5-sonnet`, `claude-3-7-sonnet-latest`, `claude-sonnet-4-6`
and `claude-opus-4-1` keep their budget.

## Response draft

Fixed: the Anthropic adapter now gives Claude 5+ the same 2048-token
thinking headroom Gemini and OpenRouter already had, added inside
`build_payload` so the planner, the bench ping, the live click resolver
and the decider all get it. Claude 3.x/4.x budgets are untouched. Tests
cover both sides of the version line.
