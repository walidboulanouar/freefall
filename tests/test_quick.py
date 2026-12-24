"""Fast actions skip the local planner."""

import asyncio

from freefall.config import Config
from freefall.live.local import LocalLiveBackend, _fallback_lines
from freefall.quick import match
from freefall.types import Frame


def test_fetch_joke_from_safari_is_a_fast_search():
    job = match("fetch a basic joke from safari")
    assert job is not None
    assert job.read is True
    assert job.query == "joke"
    assert job.app == "Safari"
    assert job.lines[0] == 'open "Safari"'
    assert any("duckduckgo.com/?q=joke" in line for line in job.lines)


def test_search_and_open_and_scroll_are_fast():
    search = match("search safari for weather")
    assert search is not None and search.query == "weather"
    both = match("open safari and scroll down")
    assert both is not None
    assert both.lines[0] == 'open "Safari"'
    assert any(line.startswith("scroll ") for line in both.lines)


def test_hosted_planner_keeps_open_and_search_for_the_model():
    from freefall.quick import match

    assert match("open Safari and search for kites") is not None


def test_plain_chat_is_not_a_fast_action():
    assert match("tell me a joke") is None
    assert match("what would you like me to do") is None
    assert match("Open the notes fixture and type hello.") is None
    assert match("open safari and mail") is None


def test_fallback_opens_safari_when_the_model_only_chats():
    assert _fallback_lines("fetch a basic joke from safari")[0] == 'open "Safari"'


def test_local_live_runs_the_joke_request_without_the_planner(monkeypatch):
    class Boom:
        supports_images = False

        async def stream(self, messages, images=None, max_tokens=400):
            raise AssertionError("planner should not run for a fast Safari request")
            yield ""

    async def fake_answer(job):
        return "Why did the scarecrow win an award?"

    monkeypatch.setattr("freefall.quick.answer", fake_answer)

    async def run():
        backend = LocalLiveBackend("", Config(provider="fake"), planner=Boom(), silence_ms=80)
        await backend.connect("sys", [])
        backend._frame = Frame(jpeg=b"", width=800, height=600, t=0)
        await backend.send_text("fetch a basic joke from safari")
        events = []
        async for ev in backend.events():
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await backend.close()
        return events

    events = asyncio.run(run())
    call = next(e for e in events if e.kind == "tool_call" and e.name == "act")
    assert call.args["lines"][0] == 'open "Safari"'
    said = next(e for e in events if e.kind == "tool_call" and e.name == "say")
    assert "scarecrow" in said.args["text"]
