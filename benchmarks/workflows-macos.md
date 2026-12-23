# macOS workflow checks

These are development runs on macOS with the ChatGPT plan and local speech recognition.
Each run began with the app or starting page open. A temporary signed test build
replayed one synthesized 24 kHz utterance through VoiceClip and HandsFree.submit.
This exercised transcription, the planner, the safety gate and the real desktop.
It did not test physical microphone pickup, live approval, or wake detection.
The test build and its automatic replay entry point are excluded from the contribution.

| Request | Observation | Intervention after the request |
| --- | --- | --- |
| Look up the word telescope in Dictionary and show its definition. | AX press and text insertion. The definition contained “telescope”, “optical” and “instrument”. | None |
| Follow the information link on this page and find the section about example domains. | Started on example.com. Observed IANA navigation and the Example Domains title. Freefall's visual check accepted the result. | None |
| On this website find the article about the Moon and go to its history section. | The first run stopped at the six-turn limit. A new run navigated to Moon#Natural_history and passed visual verification. The tab title confirmed the article. Section position was judged by the model. | One replay during development |
| Use the calculator to multiply 37 by 23 and leave the result on screen. | The first run entered the expression and stopped. A replay finished from that state. Accessibility reported 851. | One replay during development |
| On this workshop board choose pottery in the afternoon and leave the selection visible. | In Safari, AX showed the dialog, then the choices after loading, then “Pottery · Afternoon · selections 1”. Three AX presses. | None |
| Same workshop in Chrome | The button was discoverable, but clicks did not reliably advance the page. In a later run the planner reported another app in view and asked for the board. No verified selection. | Unresolved |

## Repeat the shuffled dialog check

Open [the fixture](../tests/fixtures/workshop.html) in a browser, start a Drop conversation
and say the workshop request above. Leave the page visible. Check the subject,
time and selection count. Reload between trials. The modal shuffles the buttons
and delays the second choice. No account, booking or network service is involved.

## Background interaction retest

The original Chrome failure above reproduced with a standard temporary profile.
The system hit and the app hit both returned AXScrollArea. Process-directed mouse
events were acknowledged, but the workshop did not advance. With renderer
accessibility forced on, the same page exposed an AXButton with AXPress.

The desktop client now requests Chromium's full accessibility tree for the task.
[Chromium's macOS application code](https://chromium.googlesource.com/chromium/src/+/master/chrome/browser/chrome_browser_application_mac.mm)
handles AXEnhancedUserInterface before forwarding the setter to AppKit and
debounces activation for two seconds. On this Mac the setter returned
notImplemented, yet the button appeared after the delay. The client checks the
actual hit, leaves existing enabled settings alone and balances its request
when the task ends. No Chrome flags are required for the standard profile.

The following runs used the same audio replay procedure. For background runs,
Freefall took focus before submission and the workshop window remained visible.
The observer sampled the test window's accessibility tree and Chrome's active
state. A success required the final page title with a selection count of one.
The workshop has no Freefall-specific integration.

| Configuration | Observed result | User input after replay |
| --- | --- | --- |
| Chrome, standard profile, foreground | Three AX presses. Pottery · Afternoon · selections 1 | None |
| Chrome, standard profile, background | First dispatch withheld during discovery. Three AX presses. Pottery · Afternoon · selections 1. Chrome remained inactive in samples. | None |
| Chrome, forced renderer accessibility, background | Three AX presses. Pottery · Afternoon · selections 1. Chrome remained inactive in samples. | None |
| Chrome, forced renderer accessibility, foreground | The first trial stopped for clarification with several boards in Mission Control. A fresh trial completed with three AX presses and one withheld stale dispatch. Pottery · Afternoon · selections 1 | One replay with a single board |
| Safari, workshop | The first trial reported a blank page even though the observer saw the button. On replay, three AX presses and one wait. Pottery · Afternoon · selections 1 | One replay |
| Chrome, example.com → IANA | The first trial stopped on stale targets. On replay, AXPress followed the link, the observer saw iana.org and Example Domains, and Freefall highlighted the heading. | One replay |
| Dictionary, telescope | The search field received focus and one text insertion. The previously absent definition appeared with “telescope”, “optical” and “instrument”. | None |
| Chrome, Wikipedia, Moon → history | Search and navigation were attempted. The section click failed and a URL fallback was stopped. No verified section. | Unfinished |

A later Chrome background run after visiting Wikipedia exposed a second failure
mode. The planned point (492, 475) was inside the 199 × 48 button at (392, 451).
AX reported a button with ShowMenu and ScrollToVisible, but no Press. In a
diagnostic build even a direct press returned success without opening the
dialog. This build was discarded. A subsequent test recovered the controls,
but another stopped because setup consumed the stale-target budget.

In Background desktop mode, `loading_controls` and `window_raised` mean
no click was sent. The planner waits for a frame newer than the acknowledgement
and resolves the requested control again. There are at most two such refreshes
between successful mutations. A timeout after an actual press never falls
through to a process click. The duplicate guard also covers small variations
in click position and double-click retries while the frame change counter stays
unchanged. Unrelated screen changes can still defeat this heuristic.

### Final standard-profile background repeats

Both fresh boards showed “Pottery · Afternoon · selections 1” after one
synthesized request each. The observer sampled Chrome as inactive throughout.
Each trial had one withheld click followed by three AX presses, with zero
manual clicks, keystrokes or spoken clarifications. Freefall marked the first
task done. The second page also reached the requested state, but the provider
returned a usage-limit error during final verification and Freefall stopped.
Do not count that trial as a completed agent run.

The final repeats did not exercise automatic window raising, a sign-in,
a protected confirmation or a fully obscured window. Other rows above are
development checks before the last adjustment to the setup retry budget.
