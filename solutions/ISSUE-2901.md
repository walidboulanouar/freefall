# Issue #2901 — Gemini Computer Use: map open_app and navigate to native open command instead of treating them as unsupported

- Upstream: https://github.com/walidboulanouar/freefall/issues/2901
- Status: **fixed on this branch**

## Verdict

`action_to_lines` mapped Gemini's `open_app` and `navigate` to
`say` lines ("unsupported action"), so a Computer-Use turn that
opened an app or a URL only narrated instead of doing it.

## Fix

`src/freefall/providers/gemini_computer_use.py`, `action_to_lines`:
both actions now map to the native `open` command, quoted as one
argument:

```python
if action == "open_app" and isinstance(data.get("app_name"), str):
    return [f'open "{data["app_name"]}"']
if action == "navigate" and isinstance(data.get("url"), str):
    return [f'open "{data["url"]}"']
```

Unknown actions still become `say` lines so nothing is dropped.

## Test

`tests/test_gemini_providers.py`: both actions moved from the
unsupported parametrization to `test_action_to_lines_supported_actions`,
which also re-parses each produced line through `parse_line`.

## Response draft

Fixed: Gemini Computer-Use `open_app` and `navigate` now run the
native `open` command (`open "Safari"`, `open "https://…"`) instead
of narrating an unsupported action. Test: the two cases in
`test_action_to_lines_supported_actions`.
