# ISSUE-2617: Feature request: Windows GUI layer (companion overlay, confirmation pills, Drive consent) to reach feature parity with the macOS app

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2617
- **Status:** triage

## Summary


v0.3.0 works well on Windows as a headless client, but the experience is far from the macOS app. The core is already there (Rust client: capture, UIA background acting, hooks, safe typing) — what's missing is the visual/consent layer on top. I'd like to request it, scoped in parts so it can land incrementally.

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
