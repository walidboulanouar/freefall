# ISSUE-2577: OnboardingAccessibilityTests fails on macOS 27.3: the permission is called "System & App Protection Override", the test looks for "Accessibility: "

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2577
- **Status:** needs-platform

## Summary


On macOS 27.3, `FreefallAppTests.everyOnboardingScreenGivesVoiceOverLabelsAndHints` fails:

```
✘ Test everyOnboardingScreenGivesVoiceOverLabelsAndHints() recorded an issue at OnboardingAccessibilityTests.swift:102:13:
  Expectation failed: labels.contains { $0.contains(want) }
↳ Permissions: nothing labelled "Accessibility: "
```

The other 101 tests of FreefallAppTests pass.

## Findings

The behaviour lives on macOS (the report's own environment), in the
client/capture layer this sweep cannot run: this sandbox is Linux
without a macOS machine, VM or cross-built runtime, so the report
cannot be reproduced and a fix cannot be verified against the real
stack. Nothing in the shared Python side contradicts the report.

## Status: needs-platform

No macOS environment here — reproduction and verification both need
one.

## Next

On macOS: reproduce on current main with `log_sessions = true`, and
send the `brain.log` tail around the failure plus the exact build
(version or commit). With that in hand the fix is straightforward to
land and verify.

## Response draft

Thanks for the detailed report. Reproducing and verifying this needs
a macOS machine, which this sweep does not have — the shared
Python side shows nothing contradicting what you saw. If you can
retry on current main with `log_sessions = true` and paste the
`brain.log` tail (plus your exact build), that is enough to pin it
down and land a fix.
