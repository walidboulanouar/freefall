# Issue #2684 — Safety gate does not recognise a non-English Chromium address bar: every Return asks, task stops as "command failed or denied"

- Upstream: https://github.com/walidboulanouar/freefall/issues/2684
- Status: **fixed on this branch**

## Verdict

The gate matched a browser address bar by its exact English name
("Address and search bar" / "Search or enter address") or one of two
ids; a French Chromium UI reports "Barre d'adresse et de recherche",
so `press return` in the omnibox was treated as unknown focus and
asked (and the countdown then timed out).

## Fix

`src/freefall/safety/gate.py`: `ADDRESS_BAR_NAMES` now carries
Chromium's own translations of those two strings — the verified
French pair from the report plus the German, Spanish, Italian,
Portuguese and Dutch ones. Matching stays exact and lowercase, so
form fields like "Email address" are still never treated as a bar.

## Test

`tests/test_planner_chat_return.py`: the
`test_return_in_a_search_or_address_field_takes_the_score`
parametrization gains the French omnibox
(`chrome-omnibox-fr`), asserting `press return` is allowed there too.

## Response draft

Fixed: the address-bar name list now includes the localised Chromium
names (French verified from this report, plus the other common
Chromium translations), matched exactly as before, so Return in a
French omnibox runs without asking. Test: the `chrome-omnibox-fr`
case in `test_return_in_a_search_or_address_field_takes_the_score`.
