# Issue #2823 — Live mode incorrectly treats scroll coordinates as valid click targets

- Upstream: https://github.com/walidboulanouar/freefall/issues/2823
- Status: **fixed on this branch**

## Verdict

The pixel grounder's prompt allows exactly `click X Y` or
`say "not found"`, but the parser accepted any pointer verb, so a
model that emitted `scroll 500 600` or `move 500 600` was reported as
having located the element and its coordinates were sent as a click.

## Fix

`src/freefall/live/resolve.py`, `ProviderGrounder.locate`: the reply
is accepted only when the parsed line is a `click` with x/y:

```python
if isinstance(p, Command) and p.verb == "click" and "x" in p.args:
    return int(p.args["x"]), int(p.args["y"])
```

## Test

`tests/test_live.py`: `test_grounder_follows_the_provider_coordinate_space`
now also feeds `scroll 500 600`, `move 500 600` and `say "not found"`
and asserts `locate` returns `None` for each.

## Response draft

Fixed: the grounder now accepts only `click X Y` — a scroll/move the
model emitted anyway is treated as "not found" (no click is sent to
those coordinates). Test: extended
`test_grounder_follows_the_provider_coordinate_space`.
