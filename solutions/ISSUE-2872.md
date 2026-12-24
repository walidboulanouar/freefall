# ISSUE-2872: Has anyone tested Freefall in an isolated macOS VM? Sharing my test plan

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2872
- **Status:** triage

## Summary

I'd like to try Freefall without giving it access to my main Mac, and I couldn't find an issue or docs on this. I haven't run it yet.

**Setup:** Apple Silicon host, UTM, macOS guest with 8 GB memory and 4 cores. No shared folders, no personal accounts, and a clean clone to roll back to.

**Plan**
1. Build v0.3.0 from source and run `freefall doctor`
2. Dry-run with simple text commands
3. Harmless `--live` tasks
4. Check that deleting a test file asks first
5. Voice last

**Questions**
- Are there known problems with screen capture, Accessibility permissions or the Esc kill switch in a macOS VM?
- Is there anything else you'd want tested?

I'll post my results here.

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
