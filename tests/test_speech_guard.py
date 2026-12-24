"""Self-talk, courtesy filler, and voice wake-up."""

import asyncio

from freefall.config import Config
from freefall.live.local import LocalLiveBackend
from freefall.phone.server import PhoneClient
from freefall.speech_guard import PlaybackGate, clean_reply, is_courtesy, is_echo
from freefall.providers.fake import FakeProvider


def _pcm(seconds=0.4, rate=16000, amp=8000):
    n = int(seconds * rate)
    return b"".join(int(amp).to_bytes(2, "little", signed=True) for _ in range(n))


def test_clean_reply_drops_thanks_and_welcome():
    assert clean_reply("Thanks!") == ""
    assert clean_reply("You're welcome.") == ""
    assert clean_reply("Welcome") == ""
    assert clean_reply("Opened Safari. Thanks!") == "Opened Safari."
    assert clean_reply("Type your search in the box at the top.") == "Type your search in the box at the top."
    assert "welcome" not in clean_reply("Done. You're welcome.").lower()
    joke = "Why are pirates called pirates? Because they arrr!"
    assert clean_reply(joke) == joke


def test_courtesy_and_echo_are_detected():
    assert is_courtesy("thank you")
    assert is_courtesy("You're welcome")
    assert not is_courtesy("open safari")
    assert is_echo("Why are pirates called pirates because they arrr", "Why are pirates called pirates? Because they arrr!")
    assert not is_echo("open safari", "Why are pirates called pirates? Because they arrr!")


def test_playback_gate_blocks_until_the_reply_finishes():
    gate = PlaybackGate()
    gate.hold("Opened Safari and searched for joke.", now=10.0)
    assert gate.blocked(now=10.2)
    assert not gate.blocked(now=20.0)
    assert gate.ignore_transcript("thanks")
    gate.last_said = "Opened Safari and searched for joke."
    assert gate.ignore_transcript("Opened Safari and searched for joke")


def test_local_live_ignores_a_click_and_wakes_on_real_speech():
    class Boom:
        supports_images = False

        async def stream(self, messages, images=None, max_tokens=400):
            raise AssertionError("planner should not run")
            yield ""

    async def collect(backend):
        events = []
        async for ev in backend.events():
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        return events

    async def run():
        class STT:
            async def transcribe(self, pcm, rate):
                return "scroll down"

        backend = LocalLiveBackend("", Config(provider="fake"), stt=STT(), planner=Boom(), silence_ms=80)
        await backend.connect("sys", [])
        await backend.send_audio(_pcm(0.04), 16000)
        await backend.send_audio(b"\x00\x00" * 1600, 16000)
        await asyncio.sleep(0.05)
        woke_on_click = backend._speaking or backend._busy
        await backend.send_audio(_pcm(0.25), 16000)
        await backend.send_audio(b"\x00\x00" * 1600, 16000)
        events = await asyncio.wait_for(collect(backend), 3)
        await backend.close()
        return woke_on_click, events

    woke_on_click, events = asyncio.run(run())
    assert woke_on_click is False
    assert any(e.kind == "transcript_in" and e.text == "scroll down" for e in events)


def test_local_live_does_not_answer_its_own_reply():
    class Boom:
        supports_images = False

        async def stream(self, messages, images=None, max_tokens=400):
            raise AssertionError("echo must not reach the planner")
            yield ""

    async def run():
        class STT:
            async def transcribe(self, pcm, rate):
                return "Why are pirates called pirates? Because they arrr!"

        backend = LocalLiveBackend("", Config(provider="fake"), stt=STT(), planner=Boom(), silence_ms=80)
        await backend.connect("sys", [])
        backend._gate.last_said = "Why are pirates called pirates? Because they arrr!"
        await backend.send_audio(_pcm(0.25), 16000)
        await backend.send_audio(b"\x00\x00" * 1600, 16000)
        events = []
        async for ev in backend.events():
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await backend.close()
        return events

    events = asyncio.run(run())
    assert not any(e.kind == "tool_call" for e in events)
    assert not any(e.kind == "transcript_in" for e in events)


def test_local_live_drops_thanks_instead_of_planning():
    async def run():
        backend = LocalLiveBackend(
            "",
            Config(provider="fake"),
            planner=FakeProvider(script='say "you are welcome"'),
            silence_ms=80,
        )
        await backend.connect("sys", [])
        await backend.send_text("thanks")
        await asyncio.sleep(0.05)
        busy = backend._busy
        await backend.close()
        return busy

    assert asyncio.run(run()) is False


def test_local_live_ignores_mic_while_its_reply_is_playing():
    async def run():
        class STT:
            async def transcribe(self, pcm, rate):
                return "scroll down"

        backend = LocalLiveBackend("", Config(provider="fake"), stt=STT(), planner=FakeProvider(), silence_ms=80)
        await backend.connect("sys", [])
        backend._gate.hold("Opened Safari.")
        await backend.send_audio(_pcm(0.3), 16000)
        speaking = backend._speaking
        await backend.close()
        return speaking

    assert asyncio.run(run()) is False


def test_phone_page_mutes_the_mic_while_speaking():
    from pathlib import Path

    page = Path(__file__).resolve().parents[1] / "src/freefall/phone/static/index.html"
    html = page.read_text()
    assert "if (Date.now() < muteUntil) return;" in html
    assert "+ 450" in html
    assert "echoCancellation: true" in html


def test_phone_ignores_echo_and_courtesy(tmp_path, monkeypatch):
    from freefall.phone.server import PhoneServer
    from freefall.server import Hub

    monkeypatch.setenv("FREEFALL_SPEAKER_MODEL", "off")
    server = PhoneServer(Hub(Config(provider="fake", stt="fake:hi", decider="local")), port=0, tls=False, host="127.0.0.1")

    class FakeWS:
        def __init__(self):
            self.sent = []

        async def send_json(self, data):
            self.sent.append(data)

        async def send_bytes(self, data):
            self.sent.append({"type": "audio"})

    async def run():
        client = PhoneClient(server, FakeWS())
        client.gate.last_said = "Opened Safari."
        await client.speak_out("Thanks!")
        await client.speak_out("You're welcome")
        return client.ws.sent, client.gate.ignore_transcript("Opened Safari."), client.gate.ignore_transcript("thanks")

    sent, echo, courtesy = asyncio.run(run())
    assert sent == []
    assert echo and courtesy


def test_quick_joke_task_still_matches():
    from freefall.quick import match

    job = match("fetch a basic joke from safari")
    assert job is not None
    assert job.lines[0] == 'open "Safari"'
    assert job.read is True


def test_live_mic_comes_back_after_its_own_voice():
    import json

    from test_live import local_session, tone

    class WS:
        def __init__(self):
            self.sent = []

        async def send(self, m):
            self.sent.append(m)

    async def run():
        s, _ = local_session()
        s.ws, s.local = WS(), False
        await s.receive(json.dumps({"type": "live.start", "data": {}}))
        packet = bytes([2]) + b"\0" * 12 + tone(0.04)
        s.live.playing_until = s.clock.now() + 30
        s.media(packet)
        await asyncio.sleep(0.05)
        during = s.live.metrics.audio_s
        alive = s.live is not None and any(not t.done() for t in s.live.loops)
        s.live.playing_until = s.clock.now() - 5
        s.media(packet)
        await asyncio.sleep(0.05)
        after = s.live.metrics.audio_s
        await s.live_stop()
        return during, after, alive

    during, after, alive = asyncio.run(run())
    assert during == 0
    assert alive
    assert after > 0


def test_typed_thanks_does_not_start_a_task():
    from freefall.server.session import Session

    async def run():
        s = Session(Config(provider="fake", decider="local"))
        await s.start("thanks", user=True)
        await s.start("You're welcome", user=True)
        return s.job, s.current

    job, current = asyncio.run(run())
    assert job is None and current is None


def test_local_live_wakes_again_after_playback_ends():
    async def run():
        class STT:
            async def transcribe(self, pcm, rate):
                return "scroll down"

        backend = LocalLiveBackend("", Config(provider="fake"), stt=STT(), planner=FakeProvider(), silence_ms=80)
        await backend.connect("sys", [])
        backend._gate.hold("Opened Safari.")
        await backend.send_audio(_pcm(0.3), 16000)
        blocked = backend._speaking
        backend._gate.until = 0.0
        await backend.send_audio(_pcm(0.25), 16000)
        woke = backend._speaking
        await backend.close()
        return blocked, woke

    blocked, woke = asyncio.run(run())
    assert blocked is False
    assert woke is True


def test_prompts_forbid_thanks_and_welcome():
    from freefall.brain.prompt import system_prompt
    from freefall.live.agent import LIVE_PROMPT
    from freefall.live.local import LOCAL_PROMPT

    for text in (LIVE_PROMPT, LOCAL_PROMPT, system_prompt()):
        low = text.lower()
        assert "thanks" in low and "welcome" in low


def test_say_drops_thanks_and_welcome():
    from freefall.commands import parse_line
    from freefall.server.dispatch import WireSink
    from freefall.server.session import Session
    from freefall.types import Frame

    async def run():
        s = Session(Config(provider="fake", decider="local", dry_run=True))
        s.local = True
        s.cmd_id = 1
        said = []

        async def emit(kind, **data):
            if kind == "say":
                said.append(data.get("text"))

        s.emit = emit
        sink = WireSink(s)
        frame = Frame(jpeg=b"\xff\xd8\xff", width=8, height=8, t=0)
        first = parse_line('say "Opened Safari. Thanks!"')
        second = parse_line('say "You\'re welcome"')
        await sink.execute(first, frame)
        await sink.execute(second, frame)
        return said

    assert asyncio.run(run()) == ["Opened Safari."]
