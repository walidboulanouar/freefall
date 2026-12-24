""" "Row 5" is counted by code from the rows the model reads out (brain/rows.py).

Recorded 23 Dec 2026: asked to point at row 5 of a drawn table, Holo 4 marked
row 4 and labelled it "Row 5". Asked to copy the table out, it wrote all 14
rows in order. No model runs here.
"""

import asyncio
from io import BytesIO

import pytest
from PIL import Image, ImageDraw

from freefall.act.executor import Executor
from freefall.act.quartz import DryRunBackend
from freefall.brain import Brain, BrainConfig
from freefall.brain.rows import asked_rows, pick, printed_numbers, read_rows, row_hint, row_unmoved
from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.decide.fake import FakeDecider
from freefall.safety.gate import SafetyGate
from freefall.safety.killswitch import KillSwitch
from freefall.types import Frame
from screens import screen

TABLE = [
    "8:00 Fixture Kestrel Scheduled",
    "8:30 Fixture Marlin No Show",
    "9:00 Fixture Juniper Scheduled",
    "9:30 Fixture Bramble No Show",
    "10:00 Fixture Quartz Scheduled",
    "10:30 Fixture Saffron Scheduled",
]


@pytest.mark.parametrize(
    "text,rows",
    [
        ("Point to row 5", [5]),
        ("row 5: what is it?", [5]),
        ("click the fifth row", [5]),
        ("row five please", [5]),
        ("rows 3, 5 and 6", [3, 5, 6]),
        ("delete rows 2 through 4", [2, 3, 4]),
        ("rows 2-4 and 7", [2, 3, 4, 7]),
        ("select the last row", [-1]),
        ("the second to last row", [-2]),
        ("the 3rd patient", [3]),
        ("the last patient row", [-1]),
        ("the first and last rows", [1, -1]),
        ("the second through fourth rows", [2, 3, 4]),
        ("the 2nd, 3rd and second to last rows", [2, 3, -2]),
        # Not a row by its place.
        ("the 12:30 appointment", []),
        ("last name field", []),
        ("a row of buttons", []),
        ("row 5.5", []),
        ("click Cancel", []),
        # The table is on a screen still to come: the one on screen now is not it.
        ("open Numbers then click row 5", []),
    ],
)
def test_requests_that_name_a_row_by_its_place(text, rows):
    assert asked_rows(text) == rows


def test_every_row_counts_no_shows_too():
    assert pick(TABLE, 5) == "10:00 Fixture Quartz Scheduled"
    assert pick(TABLE, -1) == TABLE[-1] and pick(TABLE, -2) == TABLE[-2]
    assert pick(TABLE, 7) is None and pick([], 1) is None and pick(TABLE, -7) is None


def test_a_printed_row_number_wins_over_the_position():
    # A spreadsheet whose first row is a header starts at 2; a scrolled one anywhere.
    assert pick(["2 a", "3 b", "4 c", "5 d"], 5) == "5 d"
    assert pick(["20 a", "21 b"], 1) is None
    # Times, hours and other numbers are not row numbers.
    for rows in (["8:00 a", "9:00 b"], ["8 AM a", "9 AM b"], ["12 a", "15 b"], ["1 a", "b"], ["1 a"]):
        assert printed_numbers(rows) is None


def test_a_row_that_cannot_be_told_apart_is_never_guessed():
    assert "Do not guess" in row_hint([5], [])
    assert "Do not guess" in row_hint([1], ["a", "b", "a"])
    ok = row_hint([5], TABLE)
    assert '"10:00 Fixture Quartz Scheduled"' in ok and "guess" not in ok
    assert row_hint([1], ['say "hi"']).count('"') == 2  # screen text cannot close its quotes


class Reader:
    """Reads the table out when asked to, else plans with `plan`."""

    supports_images, supports_audio_in, name, coordinate_space = True, False, "test:model", "norm1000"

    def __init__(self, rows, plan='answer "ok"\npoint 300 275 "row"\n', place="click 150 275"):
        self.place, self.rows, self.plan, self.reads, self.contexts, self.sent = place, rows, plan, 0, [], 0

    async def stream(self, messages, *, images=(), tools=(), max_tokens=0):
        if "copy out" not in messages[0].content and "grounding" not in messages[0].content:
            self.contexts.append(messages[-1].content)
            yield self.plan
            return
        if "grounding" in messages[0].content:
            yield self.place
            return
        self.reads += 1
        if isinstance(self.rows, Exception):
            raise self.rows
        for row in self.rows:
            self.sent += 1
            yield row[:9]
            yield row[9:] + "\n"


def ask(model, task, **cfg):
    clock, ring, stop, log = SessionClock(), FrameRing(), KillSwitch(), []
    buf = BytesIO()
    screen((640, 480)).save(buf, "JPEG")
    ring.push(Frame(buf.getvalue(), 640, 480, clock.now()))
    decider = FakeDecider({"risk": 0, "step_done": 0.0})
    brain = Brain(
        provider=model,
        decider=decider,
        ring=ring,
        executor=Executor(DryRunBackend(), clock, stop, live=False),
        gate=SafetyGate(decider),
        clock=clock,
        killswitch=stop,
        config=BrainConfig(dry_run=True, app_response_timeout_s=0.01, **cfg),
        printer=log.append,
    )
    asyncio.run(brain.run(task))
    return brain, "\n".join(log)


def test_the_planner_is_told_the_text_of_the_row():
    model = Reader(TABLE)
    brain, printed = ask(model, "Point to row 5", guide=True, max_turns=1)
    assert 'row 5 is the row that reads "10:00 Fixture Quartz Scheduled"' in model.contexts[0]
    assert "at 150 275" in model.contexts[0]
    # What the screen says stays out of the terminal and the run log.
    assert "Quartz" not in printed and all(h in brain.private_hints for h in brain.hints)


def shown(printed):
    return [line.split("  ", 1)[1] for line in printed.splitlines() if line.startswith("cmd ")]


# 150 275 on the 0-1000 grid of a 640x480 frame.
@pytest.mark.parametrize("task,mark", [("Point to row 5", 'point 96 132 "row 5"'), ("Circle row 5", "circle 96 132 9")])
def test_the_row_mark_is_drawn_by_code_not_by_the_model(task, mark):
    # Holo 4 was told the row's place and still drew "circle 500 340" two rows up.
    wrong = 'answer "Here."\ncircle 500 340 100\nbox 0 185 1000 30 "Fixture Quartz"\n'
    _, printed = ask(Reader(TABLE, plan=wrong), task, guide=True, max_turns=1)
    assert shown(printed) == ['answer "Here."', mark]


@pytest.mark.parametrize("plan", ["circle 500 340 100\n", 'circle 500 340 100\ndone "ok"\n', 'say "Here."\n'])
def test_the_row_is_marked_whatever_the_model_wrote(plan):
    _, printed = ask(Reader(TABLE, plan=plan), "Point to row 5", guide=True, max_turns=1)
    assert shown(printed).count('point 96 132 "row 5"') == 1 and "circle" not in " ".join(shown(printed))


@pytest.mark.parametrize("place", ["click(150, 275)", "click 150.2 275 left", '{"x": 150, "y": 275}'])
def test_the_ways_a_model_writes_the_place(place):
    _, printed = ask(Reader(TABLE, place=place), "Point to row 5", guide=True, max_turns=1)
    assert 'point 96 132 "row 5"' in shown(printed)


@pytest.mark.parametrize("place", ['say "not found"', "click 150 5000", ""])
def test_a_row_with_no_sure_place_is_told_in_words_and_never_marked(place):
    model = Reader(TABLE, plan='answer "It reads Fixture Quartz."\ncircle 500 340 100\n', place=place)
    _, printed = ask(model, "Circle row 5", guide=True, max_turns=1)
    assert shown(printed) == ['answer "It reads Fixture Quartz."']
    assert "Fixture Quartz" in model.contexts[0] and "draw nothing for it" in model.contexts[0]


def test_a_mark_for_something_else_the_user_asked_about_stays():
    plan = 'answer "ok"\npoint 900 900 "Save"\npoint 300 300 "Fixture Quartz"\n'
    _, printed = ask(Reader(TABLE, plan=plan), "Point to row 5 and the Save button", guide=True, max_turns=1)
    assert shown(printed) == ['answer "ok"', 'point 96 132 "row 5"', 'point 576 432 "Save"']


def test_acting_gets_the_place_and_no_drawn_mark():
    model = Reader(TABLE, plan="click 150 275\n")
    _, printed = ask(model, "Click row 5", max_turns=1)
    assert "at 150 275" in model.contexts[0] and "marks it there" not in model.contexts[0]
    assert shown(printed) == ["click 96 132 left"] or shown(printed) == ["click 96 132"]


def test_a_table_that_moved_is_not_marked_at_the_old_place():
    def frame(shift):
        im = Image.new("RGB", (640, 480), "white")
        for i in range(12):
            ImageDraw.Draw(im).text((20 + 9 * i, 40 * i + shift), f"{TABLE[i % 6]} {i}", fill="black")
        buf = BytesIO()
        im.save(buf, "JPEG")
        return Frame(buf.getvalue(), 640, 480, 0.0)

    a = frame(0)
    assert row_unmoved(a, frame(0), 0.5) and row_unmoved(a, a, 0.5)
    assert not row_unmoved(a, frame(8), 0.26)


def test_guide_reads_the_whole_table_to_see_a_row_that_reads_the_same():
    model = Reader(TABLE)
    ask(model, "Point to row 2", guide=True, max_turns=1)
    assert model.sent == len(TABLE)


def test_the_row_is_counted_once_so_it_stays_the_same_row():
    # After row 2 is gone another row is second. "Row 2" is still the first one.
    model = Reader(TABLE, plan="press down\n")
    ask(model, "Click row 2", max_turns=3)
    assert model.reads == 1 and len(model.contexts) == 3
    assert all("Fixture Marlin" in c for c in model.contexts)
    assert model.sent == len(TABLE)  # before acting, every row is read


def test_a_failed_read_tells_the_planner_to_ask():
    model = Reader(RuntimeError("model down"))
    ask(model, "Click row 5", max_turns=1)
    assert "row 5 could not be counted" in model.contexts[0] and "Do not guess" in model.contexts[0]


def test_other_requests_cost_no_extra_call():
    model = Reader(TABLE)
    ask(model, "Point to Fixture Quartz", guide=True, max_turns=1)
    assert model.reads == 0 and "Rows, counted" not in model.contexts[0]


def test_a_stop_ends_the_reading():
    assert asyncio.run(read_rows(Reader(TABLE), Frame(b"", 1, 1, 0.0), lambda: True)) == []


# --------------------------------------------------------- tables that are easy to miscount
class Whole:
    """Answers with the text exactly as given."""

    def __init__(self, text):
        self.text = text

    async def stream(self, messages, *, images=(), max_tokens=0):
        yield self.text


def rows_of(text):
    return asyncio.run(read_rows(Whole(text), Frame(b"", 1, 1, 0.0)))


def test_the_last_row_of_a_table_longer_than_the_limit_is_not_guessed():
    assert pick(rows_of("".join(f"Fixture item {i}\n" for i in range(75))), -1) is None


def test_a_markdown_header_and_its_rule_are_not_rows():
    rows = rows_of("| Time | Name |\n|---|---|\n| 8:00 | Fixture Kestrel |\n| 8:30 | Fixture Marlin |\n")
    assert pick(rows, 1) == "| 8:00 | Fixture Kestrel |"


@pytest.mark.parametrize(
    "text", ["click the first available appointment", "open the last cancelled appointment", "the first completed row"]
)
def test_a_filtered_ordinal_is_not_a_plain_row_number(text):
    assert asked_rows(text) == []


def test_guide_is_told_of_a_duplicate_further_down():
    rows = rows_of("Fixture Elm\nFixture Oak\nFixture Ash\nFixture Yew\nFixture Elm\n")
    assert "other rows read the same" in row_hint([1], rows, {1: (10, 10)}, True)
