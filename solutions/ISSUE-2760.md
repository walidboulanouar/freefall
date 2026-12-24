# Issue #2760 — Title: --brain flag forces OpenRouter default, ignores local provider config

- Upstream: https://github.com/walidboulanouar/freefall/issues/2760
- Status: **fixed on this branch**

## Verdict

A config written the way the Settings screen words it —
`planner = "lmstudio:…"` — was silently ignored (the setting is
`provider`), so the brain kept its `openrouter:anthropic/claude-haiku-5.5`
default and failed with `needs OPENROUTER_API_KEY`.
`serve --provider …` exists, but the client's `--help` does not show
it, which is why the flag looked missing.

## Fix

`src/freefall/config.py`, `load_config`: after reading a config file,
a top-level `planner` key with no `provider` key is applied as
`provider` (and counted as named, so the app-provider reconciliation
sees it):

```python
if "planner" in data and "provider" not in data:
    data["provider"] = data["planner"]
```

An explicit `provider` still wins over `planner`.

## Test

`tests/test_config_validation.py`:
`test_planner_is_provider_in_a_config_file` writes a `planner =`
config and asserts `cfg.provider` picks it up (and that a file with
both keys keeps `provider`).

## Response draft

Fixed: `planner = "…"` in a config file now sets the provider (the
name the Settings screen uses), so a local `lmstudio:`/`ollama:`
choice is honoured instead of falling back to the OpenRouter
default; an explicit `provider` key still wins. Also note
`freefall serve --provider lmstudio:…` exists on the brain side.
Test: `test_planner_is_provider_in_a_config_file`.
