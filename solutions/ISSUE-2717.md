# Issue #2717 — erase X Y W H never frees kept-drawing slots, so new kept drawings are refused

- Upstream: https://github.com/walidboulanouar/freefall/issues/2717
- Status: **fixed on this branch**

## Verdict

The brain counted only `erase @id` and `clear` as freeing a kept
drawing. A region erase (`erase X Y W H`) freed slots in the client
but not in `DrawBudget`, so after erasing several boxes the model was
still told the 8-kept cap was reached and could not draw the
replacement it had just made room for.

## Fix

`src/freefall/draw.py`: `DrawBudget` records each kept drawing's box
(`kept_regions` for named ones, `anon_regions` for anonymous) through
a new `_region()` helper that understands `w/h` shapes, `circle X Y
R` and two-corner lines/arrows. `erase X Y W H` now drops every kept
drawing the region touches (edges included, matching the client's
`store.erase(touching:)`); `erase @id`, redraw-without-keep and
`clear` keep working as before.

## Test

`tests/test_draw.py`:
`test_region_erase_frees_the_kept_drawings_it_touches` fills the
cap, region-erases a corner and checks the far kept drawings survive,
the slots come back, `erase @id` and `clear` still work.

## Response draft

Fixed: a region erase now frees the kept drawings it touches (named
and anonymous) in the brain's budget too, so the freed slots are
immediately available for new drawings. Test:
`test_region_erase_frees_the_kept_drawings_it_touches`.
