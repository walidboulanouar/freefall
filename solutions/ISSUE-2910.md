# ISSUE-2910: Feature request: Support more models and providers for Live voice conversations

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2910
- **Status:** triage

## Summary


It would be great if Freefall supported more models and providers for Live voice conversations.

As I understand it, Live voice currently relies on Gemini. I'd like to be able to choose other compatible real-time voice models and have a natural, continuous spoken conversation with them in Freefall.

For example, this could include support for OpenAI's Realtime models and other providers that offer real-time speech-to-speech capabilities.

Ideally, users could select their preferred Live voice provider and model in the settings, independently of the model used for other tasks.

This would give users more flexibility to choose a model based on availability, cost, language support, and voice …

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
