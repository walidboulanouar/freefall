# ISSUE-2997: Windows: "press return" repeats after the gate allows it, when the focused element is unknown (#2394)

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2997
- **Status:** needs-platform

## Summary

On Windows 11 with the `fix/confirm-keys-windows` branch (PR #2394), a
live run emits `press return`, the gate asks ("the focused element is
unknown"), F8 allows it, Calculator shows the result — and the run never
finishes: the next turn emits `press return` again, the same prompt
appears, and the loop repeats indefinitely. Planner feedback each round
is "No visible screen change".

## Findings

Two things are entangled and the report is honest about both: the
confirmation UI tested is PR #2394's F8/F9 (not main's y/N prompt, which
a non-interactive run cannot answer, so no baseline exists), and it was
seen once on one machine. The loop itself smells like the planner not
seeing the result — "No visible screen change" each round means the
screen comparison never notices the calculator's output, so the planner
repeats the only action it knows. Whether that is Windows capture,
screen-diff sensitivity, or planner behaviour cannot be settled without
the platform.

## Status: needs-platform

Needs a Windows 11 run (ideally on main, or with #2394's keys) with
`log_sessions = true` so the screen frames and the planner's view of
them can be compared.

## Next

On Windows: reproduce with logging, check whether the result region is
in the frames the planner sees and whether the screen diff ignores it;
if the loop is planner-side, a guard against repeating the identical
allowed line with identical "no change" feedback is the fix to try.

## Response draft

Thanks for the careful report (including the baseline limitation). The
endless repeat looks like the planner never seeing the calculator's
result — "No visible screen change" every round — but separating that
from the Windows capture path needs one logged run on Windows: current
main with `log_sessions = true`, plus the `brain.log` tail around two
loop iterations. That will show whether the result is missing from the
frames or the screen diff is blind to it.
