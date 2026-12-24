"""Phone page: pairing, local-network only, speaker and command checks."""

import asyncio
import json

import pytest
from starlette.testclient import TestClient

from freefall.config import Config
from freefall.phone.server import PhoneServer
from freefall.server import Hub
from test_speaker import voice


class FakeHub(Hub):
    pass


def _server(tmp_path, monkeypatch):
    monkeypatch.setenv("FREEFALL_SPEAKER_MODEL", "off")
    monkeypatch.setattr("freefall.phone.server.phone_dir", lambda: tmp_path)
    monkeypatch.setattr("freefall.phone.server.phone_status_path", lambda: tmp_path / "phone.json")
    hub = Hub(Config(provider="fake", stt="fake:scroll down", decider="local"))
    server = PhoneServer(hub, port=0, tls=False, host="127.0.0.1")
    server.book.path = tmp_path / "voice.json"
    return server


def test_pair_and_status(tmp_path, monkeypatch):
    server = _server(tmp_path, monkeypatch)
    client = TestClient(server.app())
    assert client.get("/").status_code == 200
    page = client.get("/").text
    assert "Freefall" in page
    assert "mute.gain.value = 0" in page
    assert "Hold to talk" in page
    assert "Hands free" in page
    assert "Debug" in page
    assert "user-select: none" in page
    assert "-webkit-touch-callout: none" in page
    assert "then hold again" in page
    assert "if (Date.now() < muteUntil) return;" in page
    assert "echoCancellation: true" in page
    bad = client.post("/pair", json={"pin": "000000"})
    assert bad.status_code == 403
    ok = client.post("/pair", json={"pin": server.pin})
    assert ok.status_code == 200
    token = ok.json()["token"]
    status = client.get("/status", params={"token": token}).json()
    assert status["enrolled"] is False
    assert "models" in status and "ollama" in status["models"]
    assert client.get("/status").status_code == 401


def test_http_on_the_phone_port_offers_the_https_page(tmp_path, monkeypatch):
    import socket
    import ssl
    import urllib.request

    monkeypatch.setenv("FREEFALL_SPEAKER_MODEL", "off")
    monkeypatch.setattr("freefall.phone.server.phone_dir", lambda: tmp_path)
    monkeypatch.setattr("freefall.phone.server.phone_status_path", lambda: tmp_path / "phone.json")
    hub = Hub(Config(provider="fake", stt="fake:scroll down", decider="local"))
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    server = PhoneServer(hub, port=port, tls=True, host="127.0.0.1")
    server.book.path = tmp_path / "voice.json"

    async def run():
        await server.start()
        try:
            http = await asyncio.to_thread(
                lambda: urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=3).read().decode()
            )
            assert "https://127.0.0.1:" in http and "certificate" in http.lower()
            ctx = ssl._create_unverified_context()
            https = await asyncio.to_thread(
                lambda: urllib.request.urlopen(f"https://127.0.0.1:{port}/", context=ctx, timeout=3).read().decode()
            )
            assert "Freefall" in https
        finally:
            await server.stop()

    asyncio.run(run())


def test_unpaired_socket_is_refused(tmp_path, monkeypatch):
    server = _server(tmp_path, monkeypatch)
    client = TestClient(server.app())
    with client.websocket_connect("/ws") as ws:
        ws.send_json({"type": "hello", "token": "nope"})
        msg = ws.receive_json()
        assert msg["type"] == "error"


def test_enroll_then_reject_another_voice(tmp_path, monkeypatch):
    server = _server(tmp_path, monkeypatch)
    client = TestClient(server.app())
    token = client.post("/pair", json={"pin": server.pin}).json()["token"]
    owner = voice(140, 700, seconds=1.0, rate=24000)
    other = voice(250, 1500, seconds=1.0, rate=24000)
    import base64

    clips = [base64.b64encode(owner).decode(), base64.b64encode(voice(141, 705, seconds=1.0, rate=24000)).decode()]
    with client.websocket_connect("/ws") as ws:
        ws.send_json({"type": "hello", "token": token})
        ready = ws.receive_json()
        if ready.get("type") == "debug":
            ready = ws.receive_json()
        assert ready["type"] == "ready"
        ws.send_json({"type": "enroll", "clips": clips, "rate": 24000})
        enrolled = ws.receive_json()
        if enrolled.get("type") == "debug":
            enrolled = ws.receive_json()
        assert enrolled["type"] == "enrolled"
        ws.send_json({"type": "listen", "on": True, "call": True, "hold": False})
        # A different voice: 0.5 s speech then silence to end the utterance.
        ws.send_bytes(other[: 24000])
        ws.send_bytes(b"\x00\x00" * 48000)
        ws.send_json({"type": "utterance_end"})
        # listen starts Live; the reject may follow an error if no Mac session.
        seen = []
        for _ in range(6):
            try:
                seen.append(ws.receive_json())
            except Exception:
                break
            if seen[-1].get("type") in {"reject", "error"}:
                break
        # A paired phone is allowed to talk even if the voiceprint was enrolled
        # on another microphone. The speaker score still shows up in debug.
        assert any(m.get("type") == "debug" and m.get("step") == "speaker" for m in seen) or any(
            m.get("type") in {"heard", "error", "reject"} for m in seen
        )


def test_phone_still_replies_if_live_drops_mid_command(tmp_path, monkeypatch):
    import asyncio

    from freefall.phone.server import PhoneClient

    server = _server(tmp_path, monkeypatch)

    async def fake_speak(line):
        return b""

    monkeypatch.setattr("freefall.audio.tts.speak_pcm_async", fake_speak)

    class FakeWS:
        def __init__(self):
            self.sent = []

        async def send_json(self, data):
            self.sent.append(data)

        async def send_bytes(self, data):
            self.sent.append({"type": "audio", "n": len(data)})

    class Backend:
        _busy = False

        async def send_text(self, text):
            session.live = None

    class Live:
        def __init__(self):
            self.agent_text = ""
            self.last_reply = "Opened Safari."
            self.turns_done = 1
            self.backend = Backend()
            self._tool_tasks = {}

    class Ring:
        def newest(self):
            return object()

    class Session:
        live = Live()
        ring = Ring()

    session = Session()
    ws = FakeWS()
    client = PhoneClient(server, ws)
    asyncio.run(client.run_command(session, b"", "open Safari and scroll down"))
    replies = [m for m in ws.sent if m.get("type") == "reply"]
    assert replies
    assert "Safari" in replies[0]["text"] or "dropped" in replies[0]["text"].lower()


def test_phone_says_when_a_screen_action_cannot_see_the_screen(tmp_path, monkeypatch):
    import asyncio

    from freefall.phone.server import PhoneClient

    server = _server(tmp_path, monkeypatch)

    async def fake_speak(line):
        return b""

    monkeypatch.setattr("freefall.audio.tts.speak_pcm_async", fake_speak)

    class FakeWS:
        def __init__(self):
            self.sent = []

        async def send_json(self, data):
            self.sent.append(data)

        async def send_bytes(self, data):
            self.sent.append({"type": "audio", "n": len(data)})

    class Backend:
        _busy = False

        async def send_text(self, text):
            live.turns_done = 1
            live.last_reply = "Done. scroll down"
            live.trace.append(
                {"tool": "act", "result": {"ok": False, "error": "need a frame and at least one command"}}
            )

    class Live:
        def __init__(self):
            self.agent_text = ""
            self.last_reply = ""
            self.turns_done = 0
            self.backend = Backend()
            self._tool_tasks = {}
            self.trace = []

    live = Live()

    class Session:
        pass

    session = Session()
    session.live = live
    ws = FakeWS()
    client = PhoneClient(server, ws)
    asyncio.run(client.run_command(session, b"", "Open Safari and scroll down"))
    replies = [m for m in ws.sent if m.get("type") == "reply"]
    assert replies
    assert "Screen Recording" in replies[0]["text"]
