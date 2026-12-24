# Diagnosing a zero-step Mac task

The operating system's Accessibility preflight, a current capture hold, and
the last problem shown are three different facts. Screen Recording's
"frames seen" is recent session evidence, not proof that the failed task got
its own fresh frame.

In the December 21 report, the apparent disagreement between permission
and the last problem did not establish a permanent permission failure.
A known task also has a five-second no-first-frame failure in the rotated
local brain log. That failure happens before target grounding or the planner
call, so model speed does not explain that run's zero steps. Its retained
log does not identify why the frame was missing. The later manually stopped
runs did not retain a conclusive original stop cause.

On the Mac, the mask's separate trust probe caches for up to one second. An
AX call may also return API-disabled even if the permission probe is on.
Those are possible explanations for a hold, not a diagnosis of the original
run. A capture warning formerly lived on the answer card after frames
resumed. The report now distinguishes the current warning from historical
task messages, and the app clears its own capture warning when safe frames
flow. A ready permission badge never overrides a masking verdict.

If a privacy hold was reported before the first frame, the planner now
uses the existing bounded hold recovery. No model sees a pre-hold frame,
including during target grounding. If no frame arrives, the task
distinguishes a reported hold from an unexplained first-frame failure.
Stop paths announce fixed local reasons for cancellation, session close,
user input, withdrawn Drive consent, or capture guard failure; no new
request content, element values, or screenshots are written to diagnostics.

Verification is offline with synthetic capture verdicts and frame buffers.
Do not disable masking or open a sign-in tab to test this change.
