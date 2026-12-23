"""Scripted planner, generated frames, local safety gate and a simulated shared browser."""
import asyncio
import json
import os
import re
import subprocess
import wave

import pytest

from brain_host import as_brain_host

from freefall import instant
from freefall.server.session import HEADER
from test_background_recovery import planner, refuse
from test_server import ack, client, frame, send, until

REQUEST = "Open Chrome, go to YouTube, and type Happy Birthday."


@pytest.mark.parametrize("speech", [False, True])
def test_shared_browser_navigation_and_type_once(monkeypatch, tmp_path, speech):
    if speech:
        if not os.getenv("FREEFALL_TEST_CANARY"):
            pytest.skip("requires macOS say and the installed local Canary model")
        monkeypatch.setenv("FREEFALL_MODELS_DIR", os.environ["FREEFALL_TEST_CANARY"])
        wav = tmp_path / "request.wav"
        subprocess.run(["say", "-v", "Samantha", "-o", str(wav), "--file-format=WAVE",
                        "--data-format=LEI16@24000", REQUEST], check=True)
        with wave.open(str(wav)) as f:
            pcm = f.readframes(f.getnframes())
    as_brain_host(monkeypatch, "macos")
    assert instant.match(REQUEST, platform="macos", app="Google Chrome") is None
    actions = ['open "Google Chrome"', 'open "https://www.youtube.com"', 'click 64 50', 'type "Happy Birthday"']
    seen = []
    planner(monkeypatch, [[actions[0]], [actions[1]], [actions[2], actions[3]], ['done "Typed"']], seen)

    async def run():
        async with client("drive", platform="macos", drive_consent=True, target_app="Google Chrome") as (ws, s):
            s.cfg.provider = "openrouter:test/planner"
            s.cfg.decider = "local"
            if speech:
                s.cfg.stt, s.cfg.stt_language = "canary:180m-flash", "en"
                await ws.send(HEADER.pack(2, 0, 1) + pcm)
                await send(ws, "input.audio.end")
            else:
                await send(ws, "input.text.append", text=REQUEST, spoken=True)
            for i, expected in enumerate([*actions, 'done "Typed"']):
                async with asyncio.timeout(6):
                    while True:
                        event = json.loads(await ws.recv())
                        data = event["data"]
                        if event["type"] == "task.updated" and data["state"] == "active":
                            assert re.findall("[a-z]+", data["title"].lower()) == re.findall("[a-z]+", REQUEST.lower())
                        if event["type"] == "confirm.request":
                            await send(ws, "confirm.reply", confirm_id=data["confirm_id"], approved=True)
                        if event["type"] == "computer.commands":
                            cmd, = data["cmds"]
                            break
                        assert event["type"] != "error", data
                assert cmd["line"] == expected and cmd["mode"] == "drive"
                await send(ws, "client.state", frontmost_app="Google Chrome")
                await ack(ws, cmd)
                await ws.send(frame(18 + i, ["red", "green", "blue", "white", "black"][i]))
            await until(ws, "task.updated", state="done")
            assert not s.stopped

    asyncio.run(run())
    assert len(seen) == 4


def test_unverified_write_stops_before_return_without_echoing_content(monkeypatch):
    as_brain_host(monkeypatch, "macos")
    planner(monkeypatch, [['type "example"', 'press return']], [])

    async def run():
        async with client("background", platform="macos") as (ws, s):
            s.cfg.provider = "openrouter:test/planner"
            await send(ws, "input.text.append", text="Fill the search field")
            cmd = (await until(ws, "computer.commands"))["cmds"][0]
            await refuse(ws, cmd, "insert_unverified: sensitive detail")
            result = await until(ws, "error", code="stopped")
            assert "type stopped" in result["message"] and "verify" in result["message"]
            assert "example" not in result["message"] and "sensitive" not in result["message"]

    asyncio.run(run())
