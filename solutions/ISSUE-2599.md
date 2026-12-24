# ISSUE-2599: The major drawbacks of this freellm

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2599
- **Status:** needs-info

## Summary

This are the drawbacks of this freellms and rectify it and impove it
No web search capability - Can't browse, fetch URLs, or access external information
No direct link generation - Can't provide clickable links or download links
No media generation - Can't create videos, audio, or raster images
No web egress - Network access is restricted
No persistent memory - Session context doesn't persist across conversations
Limited file operations - Restricted to session workspace directory
No real-time information - Fixed knowledge cutoff, can't get current data
No API integration - Can't call external services beyond provided tools
Restricted context window - Practical limits despite large token …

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
