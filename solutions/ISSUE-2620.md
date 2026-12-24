# ISSUE-2620: Planner context: multiple displays and user-level instructions (an AGENTS.md for Freefall)

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2620
- **Status:** triage

## Summary

Two gaps made Drive runs on my Mac look much less capable than the planner actually was. Both are about what the planner knows, not about the model.

### 1. The planner sees one display, apps open on another

My Mac has three displays of different sizes. Freefall captures one of them (`pick_display`). When a task opens an app or a page, macOS can put the window on a display the planner never sees.

Examples from one evening of runs:
- "Öffne die Wikipedia-Seite von Naruto in Safari." The page did open in Safari (checked through Safari itself), on the built-in display. The planner saw only the captured display, opened Safari and the page a second time, and after 27 s asked whether Safari …

## Findings

During the sweep this read as a design question or already-covered behaviour rather than a defect with a
small fix in the current tree: what it asks for either already works
as designed or is change-sized work that needs the maintainer's call
against current main. The report is detailed enough for that call.

## Status: triage

Needs a maintainer decision (intended behaviour vs. adopt as work),
not a patch from this sweep.

## Next

Confirm on current main whether the described behaviour still holds;
if it does and matches the design, close as intended (or re-label as
a feature); if it is a regression, the report's steps are enough to
reproduce and fix.

## Response draft

Thanks — triaging this against current main: it reads as a
design question or already-covered behaviour rather than a small defect. Could you confirm the behaviour
still matches what you describe on the latest build? If it does, this
is work to schedule rather than a quick fix, and the report is
detailed enough to pick up from.
