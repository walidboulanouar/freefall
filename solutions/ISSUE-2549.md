# ISSUE-2549: Windows client tests on Unix can mistake another test’s listener for the early-exit fixture

- **Upstream:** https://github.com/walidboulanouar/freefall/issues/2549
- **Status:** needs-platform

## Summary


The [early-exit test](https://github.com/walidboulanouar/freefall/blob/67d375713405aab12cea4bc5eadab121d822af71/clients/windows/src/brain.rs#L366-L381) expects a shell fixture that prints two lines and exits 3. It calls `StartedBrain::start(...).err().unwrap()`. The [test helper](https://github.com/walidboulanouar/freefall/blob/67d375713405aab12cea4bc5eadab121d822af71/clients/windows/src/brain.rs#L269-L271) drops its temporary listener before that call. If another test takes the same port, the expected error can be absent.

I first saw that exact unwrap fail on [an Ubuntu run of the same test downstream](https://github.com/starixs/SeedDive/actions/runs/50619401564/job/156193380579). The …

## Findings

The behaviour lives on Windows (the report's own environment), in the
client/capture layer this sweep cannot run: this sandbox is Linux
without a Windows machine, VM or cross-built runtime, so the report
cannot be reproduced and a fix cannot be verified against the real
stack. Nothing in the shared Python side contradicts the report.

## Status: needs-platform

No Windows environment here — reproduction and verification both need
one.

## Next

On Windows: reproduce on current main with `log_sessions = true`, and
send the `brain.log` tail around the failure plus the exact build
(version or commit). With that in hand the fix is straightforward to
land and verify.

## Response draft

Thanks for the detailed report. Reproducing and verifying this needs
a Windows machine, which this sweep does not have — the shared
Python side shows nothing contradicting what you saw. If you can
retry on current main with `log_sessions = true` and paste the
`brain.log` tail (plus your exact build), that is enough to pin it
down and land a fix.
