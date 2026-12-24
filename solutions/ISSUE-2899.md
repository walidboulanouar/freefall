# Issue #2899 — OpenCode Go plans can't be used as a provider: the Go gateway requires an x-opencode-session header

- Upstream: https://github.com/walidboulanouar/freefall/issues/2899
- Status: **fixed on this branch**

## Verdict

The OpenCode Go gateway (`https://opencode.ai/inference/go/v1`)
rejects requests without a conversation header (`x-opencode-session`,
`x-session-id` or `x-client-session-id`); `OpenAICompatibleProvider`
sent only content-type and authorization, so an OpenCode model over
openai-compatible never connected.

## Fix

`src/freefall/providers/openai_compatible.py`: when the base URL is
the OpenCode gateway, `headers()` adds a stable per-instance
`x-opencode-session` (32 hex chars, generated on first use):

```python
if "opencode.ai" in (self.base_url or ""):
    h.setdefault("x-opencode-session", self._opencode_session())
```

Other openai-compatible servers are untouched.

## Test

`tests/test_app_provider.py`:
`test_openai_compatible_sends_a_session_header_to_the_opencode_gateway`
asserts the header exists, is stable across calls, and is absent for
a localhost base URL.

## Response draft

Fixed: an openai-compatible provider pointed at the OpenCode gateway
now sends a stable `x-opencode-session` header with every request;
other servers are unaffected. Test:
`test_openai_compatible_sends_a_session_header_to_the_opencode_gateway`.
