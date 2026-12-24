# ISSUE-2987: Use local files as reference in Guide mode

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2987
- **Status:** triage

## Summary

A student uses Guide mode to study and wants to hand Freefall their
lecture notes as a reference, so explanations use the class's own
definitions and notation. Per-app notes (#143) are short instructions
for one app, not reference material.

## Findings

This is a real feature request with a real design surface: reading local
files is a new capability with permission implications (which paths,
which modes, how the contents enter context, size limits, and whether
the planner can see the file itself or only an explicit attachment).
Nothing here is a bug in current behaviour — Guide correctly explains
only what is on screen today.

## Status: triage

Design/maintainer call: accept the feature and scope it, or decline and
point at the current workaround (paste excerpts into the task or notes).

## Next

If accepted: a minimal shape is an explicit attach-style action that
reads one user-named file into Guide's context with a size cap and no
ambient file access; that keeps the permission story simple.

## Response draft

Logged as a feature for the maintainer to scope: letting Guide take a
local file as reference material (lecture notes) means a new
"read this file" capability with its own permission and size rules.
Current workaround is pasting the excerpts into the task or per-app
notes.
