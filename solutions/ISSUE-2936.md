# ISSUE-2936: Community Distribution: Linux GUI + Standalone AppImage (FreeFall-for-Linux) 🧡

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2936
- **Status:** triage

## Summary

Hi @walidboulanouar! 👋
We read CONTRIBUTING.md and noticed that outside PRs are reviewed and ported manually—and since our project is a standalone packaging/GUI wrapper rather than a change to the core Rust client in clients/, we wanted to share it here as an Issue first!
Our team built an unofficial Linux GUI wrapper and x86_64 AppImage around the unmodified upstream v0.3.0 Rust client and Python brain so Linux users can get a graphical experience alongside the CLI.

**Repository:**  https://github.com/graytellbot/freefall-for-linux

Highlights & Alignment with Freefall's Safety Rules:

• Unmodified Upstream Core: Bundles the exact v0.3.0 Linux Rust client and standalone Python brain …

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
