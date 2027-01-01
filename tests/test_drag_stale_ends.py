"""A drag is stale when the screen changed at either end, not anywhere between."""

import asyncio
from io import BytesIO
from unittest.mock import AsyncMock

import pytest
from PIL import Image, ImageDraw

from freefall.commands import parse_line
from freefall.config import Config
from freefall.server.dispatch import WireSink, stale
from freefall.server.session import HEADER, Session
from freefall.types import Frame

DRAG = "drag 808 489 900 581"


def frame(seq, t, box=None):
    im = Image.new("RGB", (1280, 831), "white")
    if box:
        ImageDraw.Draw(im).rectangle(box, fill="black")
    buf = BytesIO()
    im.save(buf, "JPEG", quality=80)
    return Frame(seq=seq, t=t, jpeg=buf.getvalue(), width=1280, height=831)


@pytest.mark.parametrize(
    ("box", "expected"),
    [
        ((848, 528, 860, 546), False),  # the pointer, between the two ends
        ((800, 480, 816, 498), True),  # the handle the drag starts on
        ((892, 573, 908, 589), True),  # the place it drops on
    ],
)
def test_drag_compares_only_its_two_ends(box, expected):
    old, latest = frame(1, 0.0), frame(2, 3.0, box)
    assert stale(parse_line(DRAG, width=1280, height=831), old, latest, 3.0) is expected


def sent(line, box, age):
    """Run `line`, written against frame 1 `age` seconds ago, while frame 2
    shows `box`. Returns the result and the command the client got, if any."""

    async def run():
        s = Session(Config(decider="fake"), ws=AsyncMock())
        s.cmd_id = "test"
        s.request = AsyncMock(return_value={"ok": True})
        try:
            s.media(HEADER.pack(1, 0.5, 1) + frame(1, 0.0).jpeg)
            old = s.ring.newest()
            s.media(HEADER.pack(1, 0.5, 2) + frame(2, 0.0, box).jpeg)
            old.t = s.clock.now() - age
            res = await WireSink(s).execute(parse_line(line, width=1280, height=831), old)
            calls = s.request.await_args_list
            return res, calls[0].kwargs["cmds"][0] if calls else None
        finally:
            await s.close()

    return asyncio.run(run())


def test_old_drag_goes_out_on_the_frame_it_was_checked_on():
    # The client has its own stale check, which counts from this frame.
    res, cmd = sent(DRAG, (848, 528, 860, 546), age=3)
    assert res.error is None and cmd["frame_seq"] == cmd["seq"] == 2


def test_old_drag_with_a_changed_end_is_not_sent():
    res, cmd = sent(DRAG, (892, 573, 908, 589), age=3)
    assert res.error == "stale_target" and cmd is None


@pytest.mark.parametrize(("line", "age"), [(DRAG, 0), ("click 808 489", 3)])
def test_young_drags_and_clicks_keep_their_frame(line, age):
    res, cmd = sent(line, (100, 100, 120, 120), age)
    assert res.error is None and cmd["frame_seq"] == 1
