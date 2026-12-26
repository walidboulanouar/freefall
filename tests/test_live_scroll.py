"""Live scroll (public #3026): "scroll down" scrolled the browser tab
instead of the page, by 5 px, and still reported success."""

import asyncio
from contextlib import contextmanager
from io import BytesIO
from types import SimpleNamespace
from unittest.mock import AsyncMock

from PIL import Image

from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.config import Config
from freefall.live.agent import LIVE_PROMPT, LiveAgent
from freefall.live.fake import FakeLiveBackend
from freefall.server.dispatch import SessionBrain
from freefall.server.session import Session
from freefall.types import Frame

# The reporter's page: the tab shares its title with the web area.
PAGE = [
    dict(role="AXTab", title="dog leashes - Google Search", x=100, y=10, w=200, h=30),
    dict(role="AXTextField", title="Address", value="google.com/search?q=dog+leashes", x=100, y=50, w=600, h=30),
    dict(role="AXWebArea", title="dog leashes - Google Search", x=0, y=90, w=1280, h=700),
    dict(role="AXButton", title="Jev result 1", id="result-1", x=907, y=612, w=90, h=16),
    dict(role="AXTextArea", title="Notes editor", x=100, y=200, w=400, h=200),
]


def _jpeg(w=1280, h=831):
    buf = BytesIO()
    Image.new("RGB", (w, h), "black").save(buf, "JPEG")
    return buf.getvalue()


def _session():
    cfg = Config(provider="fake:scripted", decider="local", grounder="", live_provider="fake:fixture")
    s = Session(cfg)
    s.capabilities = {"ax.query"}
    s.ring.push(Frame(_jpeg(), 1280, 831, s.clock.now()))

    async def ax_query():
        return PAGE

    s.ax_query = ax_query
    return s


def test_prompt_teaches_bare_scroll_not_a_five_pixel_example():
    assert "scroll down" in LIVE_PROMPT and "scroll up" in LIVE_PROMPT
    assert "0 5" not in LIVE_PROMPT


def test_bare_scroll_down_and_up_aim_at_the_page_centre():
    async def run():
        s = _session()
        await s.live_start()
        try:
            a = s.live
            assert await a._resolve_line("scroll down") == ("scroll 640 415 0 600", None)
            assert await a._resolve_line("scroll up") == ("scroll 640 415 0 -600", None)
            assert await a._resolve_line("- scroll down") == ("scroll 640 415 0 600", None)
        finally:
            await s.live_stop()

    asyncio.run(run())


def test_scroll_target_that_resolves_to_the_tab_or_a_field_is_redirected_to_the_page():
    async def run():
        s = _session()
        await s.live_start()
        try:
            a = s.live
            # "dog leashes page" matches the tab (same words as the page).
            resolved, err = await a._resolve_line('scroll @"dog leashes page" 0 600')
            assert err is None and resolved == "scroll 640 415 0 600"
            resolved, err = await a._resolve_line('scroll @"address field" 0 600')
            assert err is None and resolved == "scroll 640 415 0 600"
            # A real page element keeps its own point.
            resolved, err = await a._resolve_line('scroll @"Jev result 1" 0 600')
            assert err is None and resolved == "scroll 952 620 0 600"
            # A text area scrolls, so it keeps its own point too.
            resolved, err = await a._resolve_line('scroll @"notes editor" 0 600')
            assert err is None and resolved == "scroll 300 300 0 600"
        finally:
            await s.live_stop()

    asyncio.run(run())


def _agent(mode, after, posted_client_t=None):
    """An agent whose scroll runs `after(ring)` instead of touching a screen.

    The session's live_screen_moved is the real SessionBrain check, fed the
    dispatch record live_act would leave: seq/change count from before the
    input, the client's post time from its ack."""
    ring = FrameRing()
    ring.push(Frame(b"", 1280, 831, 0.0))
    brain = object.__new__(SessionBrain)
    brain.ring = ring
    brain.cfg = SimpleNamespace(app_response_timeout_s=0.05)
    brain._last_dispatch_t = None
    brain._last_dispatch_client_t = None
    brain._last_posted_client_t = None
    brain._changes_at_mutation = None
    brain._seq_at_mutation = None

    async def live_act(lines):
        brain._seq_at_mutation = ring.seq
        brain._changes_at_mutation = ring.changes
        after(ring)
        brain._last_dispatch_t = 0.5
        brain._last_dispatch_client_t = posted_client_t
        brain._last_posted_client_t = posted_client_t
        return [lines[0] + " (ok)"]

    @contextmanager
    def live_turn():
        yield True

    session = SimpleNamespace(
        ring=ring,
        clock=SessionClock(),
        live_act=live_act,
        live_screen_moved=brain.screen_moved,
        live_turn=live_turn,
        mode=mode,
        cfg=SimpleNamespace(app_response_timeout_s=0.05),
    )
    agent = LiveAgent(session, FakeLiveBackend(), None, None)
    agent._resolve_line = AsyncMock(side_effect=lambda line: (line, None))
    return agent


def _after_act(frame):
    """Push `frame` shortly after live_act returns: captured after the
    input was posted, which is the only frame that can show its result."""

    def after(ring):
        async def push():
            await asyncio.sleep(0.01)
            ring.push(frame)

        asyncio.get_running_loop().create_task(push())

    return after


def test_scroll_that_moves_the_screen_reports_success():
    agent = _agent("drive", _after_act(Frame(b"", 1280, 831, 1.0, changed=True)))
    result = asyncio.run(agent.tool_act(["scroll 640 415 0 600"]))
    assert result["ok"] is True


def test_scroll_that_moves_nothing_is_an_error_not_a_success():
    agent = _agent("drive", _after_act(Frame(b"", 1280, 831, 1.0, changed=False)))
    result = asyncio.run(agent.tool_act(["scroll 640 415 0 600"]))
    assert result["ok"] is False and "nothing on screen moved" in result["error"]


def test_late_frame_captured_before_the_scroll_does_not_count_as_moved():
    # Captured at client t=10, before the input posted at t=20, but it only
    # arrives after the ack: arrival order must not make it the result.
    frame = Frame(b"", 1280, 831, 1.0, changed=True, meta={"captured": 10.0})
    agent = _agent("drive", _after_act(frame), posted_client_t=20.0)
    result = asyncio.run(agent.tool_act(["scroll 640 415 0 600"]))
    assert result["ok"] is False and "nothing on screen moved" in result["error"]


def test_result_frame_that_arrives_before_the_ack_counts():
    # Pushed while live_act runs, before the ack returns, but captured at
    # client t=30, after the input posted at t=20: it can already be the
    # scroll's result, so it counts.
    frame = Frame(b"", 1280, 831, 1.0, changed=True, meta={"captured": 30.0})
    agent = _agent("drive", lambda ring: ring.push(frame), posted_client_t=20.0)
    result = asyncio.run(agent.tool_act(["scroll 640 415 0 600"]))
    assert result["ok"] is True


def test_model_written_raw_scroll_point_is_still_refused():
    async def run():
        s = _session()
        await s.live_start()
        try:
            a = s.live
            # The @ref is not the scroll point here: 500 300 is the model's
            # own guess, so the raw-coordinate guard still refuses it.
            resolved, err = await a._resolve_line('scroll 500 300 @"Jev result 1"')
            assert resolved is None and "raw coordinates" in err
        finally:
            await s.live_stop()

    asyncio.run(run())


def test_scroll_is_decided_by_the_parsed_verb_not_the_raw_text():
    # Spacing the raw-text check would miss still counts as a scroll.
    agent = _agent("drive", _after_act(Frame(b"", 1280, 831, 1.0, changed=True)))
    result = asyncio.run(agent.tool_act(["  scroll   640 415 0 600"]))
    assert result["ok"] is True
    # A line that only mentions scrolling is not a scroll: no frame check.
    agent = _agent("drive", lambda ring: None)
    result = asyncio.run(agent.tool_act(['type "scroll down"']))
    assert result["ok"] is True


def test_scroll_with_no_new_frame_is_not_reported_as_done():
    agent = _agent("drive", lambda ring: None)
    result = asyncio.run(agent.tool_act(["scroll 640 415 0 600"]))
    assert result["ok"] is False and "no new screen frame" in result["error"]


def test_dry_run_scroll_is_not_checked_against_the_screen():
    agent = _agent("dry-run", lambda ring: None)
    result = asyncio.run(agent.tool_act(["scroll 640 415 0 600"]))
    assert result["ok"] is True
