# Issue #2968 — An unquoted answer that starts with a number is refused ("answer 3 emails are unread")

- Upstream: https://github.com/walidboulanouar/freefall/issues/2968
- Status: **fixed on this branch**

## Verdict

`draw.parse` read the leading number of an unquoted `answer` as the X of
the place form (`answer X Y "text"`), so the unquoted-text path was never
tried: `answer 42` and `answer 3 emails are unread` were rejected
(`answer needs "text"`, `unknown answer option 'of'`). A refused line makes
the brain loop skip the rest of that reply — drawings and `done` — and ask
the model again.

## Fix

`src/freefall/draw.py` (`parse`), with the same change in the Rust parser
`clients/brain/lines/src/draw.rs`: in an `answer`, a leading number is a
place only when Y or quoted text follows it. `answer 10 20 "Here"` keeps
its meaning; `answer 10 20` and `answer 10 "Here"` are still refused;
a lone number or a number before a word is the answer's text.

## Test

`tests/test_draw.py::test_answer_with_a_leading_number_is_text_unless_a_place_follows`
covers the three accepted lines, the place form, and the two still-refused
forms. The Rust parser mirrors the Python rules (same tokens, same order).

## Response draft

Fixed: an `answer` whose text starts with a number is now the text, not a
misread place — `answer 42` and `answer 3 emails are unread` are accepted,
while `answer 10 20 "Here"` still places a card and the incomplete place
forms are still refused. Both the Python and Rust parsers got the same
rule, with tests.
