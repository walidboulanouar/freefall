"""Local Live: VAD, speech-to-text and the planner stay on this Mac."""

import asyncio

from freefall.config import Config
from freefall.live import make_backend
from freefall.live.local import LocalLiveBackend, _command_lines, is_local_live, planner_spec
from freefall.providers.fake import FakeProvider


class FakeSTT:
    async def transcribe(self, pcm, rate):
        return "scroll down"


def _pcm(seconds=0.4, rate=16000, amp=8000):
    n = int(seconds * rate)
    return b"".join(int(amp).to_bytes(2, "little", signed=True) for _ in range(n))


def test_command_lines_accept_plain_and_act_wrappers():
    assert _command_lines('open "Safari"\nscroll down') == ['open "Safari"', "scroll down"]
    assert _command_lines('act(["open safari", "scroll down"])') == ['open "Safari"', "scroll down"]
    assert _command_lines('open "Safari"    scroll down') == ['open "Safari"', "scroll down"]


def test_small_frame_shrinks_a_large_screenshot():
    from io import BytesIO

    from PIL import Image

    from freefall.live.local import _small_frame
    from freefall.types import Frame

    buf = BytesIO()
    Image.new("RGB", (1280, 800), (20, 40, 60)).save(buf, format="JPEG")
    frame = Frame(buf.getvalue(), 1280, 800, 0.0)
    small = _small_frame(frame)
    assert small is not None
    assert max(small.width, small.height) <= 768


def test_local_live_specs():
    assert is_local_live("local:")
    assert is_local_live("local-live:qwen3-vl:4b-instruct")
    assert not is_local_live("gemini-live:gemini-live-1")
    cfg = Config(provider="ollama:qwen3-vl:4b-instruct")
    assert planner_spec("", cfg) == "ollama:qwen3-vl:4b-instruct"
    assert planner_spec("qwen3-vl:4b-instruct", cfg) == "ollama:qwen3-vl:4b-instruct"
    assert planner_spec("local-model", cfg) == "ollama:local-model"
    assert planner_spec("ollama:llama3.2", cfg) == "ollama:llama3.2"


def test_make_backend_builds_local_live():
    backend = make_backend("local:", Config(provider="fake", stt="fake:hi"))
    assert isinstance(backend, LocalLiveBackend)


def test_instant_command_skips_the_planner():
    from freefall.types import Frame

    class Boom:
        supports_images = False

        async def stream(self, messages, images=None, max_tokens=400):
            raise AssertionError("planner should not run for an instant command")
            yield ""

    async def run():
        backend = LocalLiveBackend("", Config(provider="fake"), stt=FakeSTT(), planner=Boom(), silence_ms=80)
        await backend.connect("sys", [])
        backend._frame = Frame(jpeg=b"", width=800, height=600, t=0)
        await backend.send_text("scroll down")
        events = []
        async for ev in backend.events():
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await backend.close()
        return events

    events = asyncio.run(run())
    call = next(e for e in events if e.kind == "tool_call" and e.name == "act")
    assert any(line.startswith("scroll ") for line in call.args["lines"])


def test_local_live_turns_speech_into_act_lines():
    async def run():
        backend = LocalLiveBackend(
            "",
            Config(provider="fake"),
            stt=FakeSTT(),
            planner=FakeProvider(script='scroll down\nsay "done"'),
            silence_ms=80,
        )
        await backend.connect("sys", [])
        await backend.send_audio(_pcm(0.25), 16000)
        await backend.send_audio(b"\x00\x00" * 1600, 16000)
        events = []
        async def collect():
            async for ev in backend.events():
                events.append(ev)
                if ev.kind == "turn_complete":
                    break
        await asyncio.wait_for(collect(), 3)
        await backend.close()
        return events

    events = asyncio.run(run())
    kinds = [e.kind for e in events]
    assert "transcript_in" in kinds
    call = next(e for e in events if e.kind == "tool_call")
    assert call.name == "act"
    assert any("scroll" in line for line in call.args["lines"])


def test_urdu_live_fallback_reply_is_urdu():
    backend = LocalLiveBackend("", Config(provider="fake", stt_language="ur"), stt=FakeSTT(), planner=FakeProvider())
    assert backend._done_line("سفاری کھولو").startswith("ہو گیا")


def test_typed_command_marks_the_backend_busy_until_the_plan_finishes():
    async def run():
        backend = LocalLiveBackend(
            "",
            Config(provider="fake"),
            stt=FakeSTT(),
            planner=FakeProvider(script='open "Safari"    scroll down'),
            silence_ms=80,
        )
        await backend.connect("sys", [])
        await backend.send_text("open safari and scroll down")
        assert backend._busy is True
        events = []
        async for ev in backend.events():
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await asyncio.sleep(0)
        busy_after = backend._busy
        await backend.close()
        return events, busy_after

    events, busy_after = asyncio.run(run())
    assert any(e.kind == "transcript_out" for e in events)
    assert busy_after is False
