# ISSUE-2701: Proposal: support ElevenLabs Scribe (and other non-OpenAI-compatible services) for speech-to-text

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2701
- **Status:** triage

## Summary


Let push to talk use **ElevenLabs Scribe** (for example `scribe_v3`) as a hosted speech-to-text option, and more generally make it easy to add transcription services whose API is **not** OpenAI-compatible.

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
