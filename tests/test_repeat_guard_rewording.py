"""The repeated-step guard compares actions, not the model's wording.

`_repeats` recorded `cmd.as_written` and compared those strings, so the same
click written a second way started the count over. The feedback the guard
appends asks the model to "Do something different", which a model can answer
by reformatting the line it already wrote, and then the run burns every turn
instead of stopping.
"""

import asyncio

import pytest

from freefall.commands import action_key, parse_line
from test_brain import _clicks, _live

# One click at (1, 1), six ways. \d matches any Unicode decimal digit, which is
# where the Arabic-Indic spelling comes from.
SPELLINGS = ["click 1 1", "click  1  1", "click 1, 1", "CLICK 1 1", "click 1 1 left", "click \u0661 \u0661"]


def test_every_spelling_parses_to_one_action() -> None:
    keys = {action_key(parse_line(s, width=1280, height=800)) for s in SPELLINGS}
    assert len(keys) == 1, keys


@pytest.mark.parametrize("other", SPELLINGS[1:])
def test_a_reworded_repeat_is_still_a_repeat(other) -> None:
    # Three turns: the same click each time, reworded. The third must be
    # skipped, as three identical lines already are.
    brain, _, backend, _ = _live([f"{SPELLINGS[0]}\n", f"{other}\n", f"{SPELLINGS[0]}\n"])
    result = asyncio.run(brain.run("select"))
    assert result.status == "stuck", f"{other!r} reset the repeat count"
    assert _clicks(backend) == 2, f"{other!r} let a third click through"


def test_identical_lines_still_stop(                ) -> None:
    # The control: this is what already worked.
    brain, _, backend, _ = _live(["click 1 1\n"] * 3)
    result = asyncio.run(brain.run("select"))
    assert result.status == "stuck" and _clicks(backend) == 2


def test_a_genuinely_different_action_still_resets() -> None:
    # The control that matters most: the guard must not start calling
    # different actions the same. A different point is a different action, so
    # none of these three turns is a repeat of the one before it. max_turns
    # stops the harness before it replays the last line into a third copy.
    brain, _, backend, _ = _live(["click 1 1\n", "click 20 20\n", "click 1 1\n"], max_turns=3)
    result = asyncio.run(brain.run("select"))
    assert result.status != "stuck"
    assert _clicks(backend) == 3


def test_a_different_button_is_a_different_action() -> None:
    keys = {action_key(parse_line(s, width=1280, height=800)) for s in ("click 1 1", "click 1 1 right")}
    assert len(keys) == 2
