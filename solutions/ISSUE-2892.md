# ISSUE-2892: Frustrated to wait for this app to work on Linux, I re-wrote it myself to work on my CachyOS system, and improved it...

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2892
- **Status:** triage

## Summary

Progress felt really slow on Freefall for Linux, so I decided not to wait on them to eventually make it work, and instead re-constructed it myself... I did exactly what Freefall did with Skydive, and just worked with Claude to re-engineer Freefall to my personal whims and force it to run on Linux. I was able to get it working in a little more than two hours...
If anyone is curious how to do it, feel free to ask whatever you need, and I'll try to help.
I had already written my own multi-feature/functionality Local AI python app, with tkinter, PiperTTS, Whisper, sounddevice, numpy , soundfile , threading, chromadb, chromadb.utils, PIL import Image, ImageTk, librosa, json and yt_dlp for music. …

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
