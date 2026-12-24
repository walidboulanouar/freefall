# ISSUE-2889: macOS 0.3.0: long "Thinking" delays with push to talk on a ChatGPT plan, and "close" commands stop

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2889
- **Status:** triage

## Summary

I gave up after 3 to 4 hours and was asked on Twitter to share what went wrong. I wanted Skydive-style voice control using my ChatGPT plan.

**Setup:** Freefall 0.3.0, M4 Mac with 16 GB, macOS 27.4, `chatgpt:default`, `local` decider, push to talk, Drive mode. I've since uninstalled it.

### 1. Too slow (the main reason I quit)
It sat on "Thinking" after I spoke, with no sign of what it was doing.
- `whisper:turbo`: about 8 s to transcribe a short test command
- `whisper:small`: about 1.6 to 2.7 s
- Planning on the ChatGPT plan: 2.6 to 5 s per step

That's an estimated 13 s before the first action with Turbo. Small still took 4 to 6 s per request after transcription. "Open Calendar", an …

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
