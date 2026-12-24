# ISSUE-2778: Question for maintainers: which direction should Linux desktop UI work take?

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2778
- **Status:** triage

## Summary

Hi @walidboulanouar,

I would like your direction before more time goes into Linux desktop UI work.

Where Linux stands today:
- The v0.3.0 AppImage starts the brain and the terminal client; there is no desktop window (#833, #2353).
- Several desktop UI proposals are open, using different stacks: #1706 (Tauri 2), #2405 (GTK 4/libadwaita over a JSON-lines bridge in `clients/core`), #1294, #1762 (PyQt6), #2120, plus Windows shells (#2410, #2741).
- Some Wayland backend gaps also affect any UI: portal app ID (#1640), ScreenCast `restore_token` (#2608), GlobalShortcuts on GNOME/COSMIC/Hyprland (#820, #2392).

Questions:
1. Which direction do you want for the Linux desktop UI, if any: one of the …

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
