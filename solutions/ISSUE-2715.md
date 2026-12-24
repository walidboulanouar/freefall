# Issue #2715 — A copy line is refused as stale_target, which drops the turn's done

- Upstream: https://github.com/walidboulanouar/freefall/issues/2715
- Status: **fixed on this branch**

## Verdict

`copy X Y W H` posts no input — it cuts a region out of the turn's
own frame — but it went through the stale-target check meant for
clicks, so any change near the region made it fail `stale_target`
even though the picture came from the frame the model just saw.

## Fix

`src/freefall/server/dispatch.py`: `copy` joins `inspect` in
`READS_ITS_FRAME`, the existing exclusion for commands that read the
turn's own frame and post nothing (the same rationale as #938):

```python
READS_ITS_FRAME = frozenset({"inspect", "copy"})
```

## Test

`tests/test_inspect_never_aborts.py`: the #938 stale-frame test now
also asserts the same frames make `click 250 120` stale but not
`copy 100 60 120 80`.

## Response draft

Fixed: `copy` is excluded from the stale-target check (it posts no
input; the crop comes from the turn's own frame), so a changed
screen no longer turns it into `stale_target`. Test: the extended
`test_a_changed_screen_does_not_make_inspect_stale`.
