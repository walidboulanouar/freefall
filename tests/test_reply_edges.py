"""Reply shapes a local model really writes: a sentence that starts with a
bracket, fractions of the screen, JSON over several lines."""

import pytest

from freefall.commands import Command, parse_all


def verbs(text):
    return [p.verb for p in parse_all(text, width=640, height=400) if isinstance(p, Command)]


@pytest.mark.parametrize("prose", ["[Plan] I will press Save.", "{thinking} press Save", "[1] First, Save:"])
def test_a_bracketed_sentence_does_not_swallow_the_commands_after_it(prose):
    assert verbs(f'{prose}\nclick 10 20\ndone "x"\n') == ["click", "done"]


@pytest.mark.parametrize(
    "reply, want",
    [
        ('{\n"action": "click",\n"point": [10,\n20]\n}\ndone "x"\n', ["click", "done"]),  # over several lines
        ('{"action": "click", "point": [10, 20]} then Save\ndone "x"\n', ["done"]),  # refused, and said so
    ],
)
def test_json_replies_still_read_as_json(reply, want):
    assert verbs(reply) == want
    assert len(parse_all(reply, width=640, height=400)) == 2


def test_a_fractional_point_is_not_a_click_in_the_corner():
    assert verbs('{"action": "click", "point": [0.53, 0.21]}\n') == []
