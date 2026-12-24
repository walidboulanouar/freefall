# ISSUE-2703: why dose the app keep appearing ''task stop: command faild or denied.''

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2703
- **Status:** needs-info

## Summary

Devices: mac
Version: 0.30
provider: Deepseek-flash
mode: Background

i would like it to open other apps, why dose it keep appearing "task stop: command faild or denied "

## Findings

As written the report is missing what reproduction needs — the exact
version/build, the steps or log around the failure, or the output
that would show which component misbehaved — so there is nothing to
change in the tree yet. The write-up itself is clear; it just needs
the accompanying evidence.

## Status: needs-info

Cannot be acted on until the missing details arrive.

## Next

Please add: the exact Freefall version (or commit), reproduction
steps from a clean start, and the `brain.log` / session-log tail
around the moment it happens (plus `freefall doctor` output if a
model or voice setup is involved). With those this can be reproduced
and fixed in one pass.

## Response draft

Thanks for writing this up. To reproduce it we are missing the
 essentials: the exact version/build you ran, clean reproduction
steps, and the `brain.log` (or session log) tail around the failure
— `freefall doctor` output too if a model or voice setup is
involved. With those added this can be reproduced and fixed in one
pass.
