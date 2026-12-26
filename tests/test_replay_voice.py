"""Push-to-talk timings in local session logs and replay (issue #2889)."""

import asyncio
import json
from unittest.mock import AsyncMock, Mock

from freefall.cli import main
from freefall.providers.fake import FakeProvider
from freefall.telemetry import read_run
from test_early_stt import CountingSTT, quiet, voiced
from test_routines import app


def test_replay_separates_transcription_from_planner_latency(tmp_path, monkeypatch, capsys):
    async def run():
        async with app(tmp_path, monkeypatch) as client:
            s = client.session
            planner = FakeProvider(script='done "finished"\n')
            monkeypatch.setattr("freefall.server.session.get_provider", lambda *_: planner)
            monkeypatch.setattr("freefall.server.session.make_stt", lambda *_: CountingSTT())
            s.audio.extend(voiced(500))
            await client.receive("input.audio.end")
            await s.transcription
            await s.job
            return s.telemetry.path

    path = asyncio.run(run())
    events = read_run(path)
    (speech,) = [e for e in events if e["type"] == "stt"]
    turn = next(e for e in events if e["type"] == "turn_done")
    assert set(speech) == {"type", "t", "wait_ms"}
    assert speech["wait_ms"] >= 0
    assert main(["replay", str(path)]) == 0
    output = capsys.readouterr().out
    assert output.index(f"Transcribing: {speech['wait_ms']:.1f} ms") < output.index(
        f"Planning (first token): {turn['ttft_ms']:.1f} ms"
    )


def test_early_miss_and_full_transcription_are_one_wait(tmp_path, monkeypatch):
    async def run():
        async with app(tmp_path, monkeypatch) as client:
            s = client.session
            now = 0.0
            monkeypatch.setattr(s.clock, "now", lambda: now)

            async def miss():
                nonlocal now
                now += 0.25
                return None

            async def transcribe(pcm):
                nonlocal now
                now += 1.5
                return "stop"

            monkeypatch.setattr(s, "transcribe", transcribe)
            monkeypatch.setattr(s, "stop", AsyncMock())
            await s.listen(voiced(500), early=Mock(take=miss))
            s.stop.assert_awaited_once()
            return s.telemetry.path

    events = read_run(asyncio.run(run()))
    assert [(e["type"], e["wait_ms"]) for e in events if e["type"].startswith("stt")] == [("stt", 1750.0)]


def test_timing_log_write_failure_does_not_drop_spoken_stop(tmp_path, monkeypatch):
    async def run():
        async with app(tmp_path, monkeypatch) as client:
            s = client.session
            monkeypatch.setattr(s.telemetry, "event", Mock(side_effect=OSError("disk full")))
            monkeypatch.setattr("freefall.server.session.make_stt", lambda *_: CountingSTT("stop"))
            monkeypatch.setattr(s, "stop", AsyncMock())
            await s.listen(voiced(500))
            s.stop.assert_awaited_once()

    asyncio.run(run())


def test_silence_and_app_transcripts_have_no_server_transcription_time(tmp_path, monkeypatch):
    async def run():
        async with app(tmp_path, monkeypatch) as client:
            s = client.session
            await s.listen(quiet(500))
            await s.heard("scroll down")
            await s.job
            return s.telemetry.path

    assert not any(e["type"].startswith("stt") for e in read_run(asyncio.run(run())))


def test_replay_early_and_older_sessions(tmp_path, capsys):
    path = tmp_path / "voice.jsonl"
    events = [
        {"type": "stt_early", "t": 2.5, "wait_ms": 0},
        {"type": "turn_done", "ttft_ms": None, "text": "first"},
        {"type": "turn_done", "text": "second"},
        {"type": "turn_done", "ttft_ms": "unknown", "text": "third"},
        {"type": "turn_done", "ttft_ms": 2500.21, "text": "fourth"},
    ]
    path.write_text("".join(json.dumps(e) + "\n" for e in events), encoding="utf-8")
    assert main(["replay", str(path)]) == 0
    output = capsys.readouterr().out
    assert "Transcribing (early): 0.0 ms" in output
    assert output.count("Planning (first token)") == 1
    assert "Planning (first token): 2500.2 ms" in output


def test_replay_does_not_print_voice_timings_before_a_corrupt_record(tmp_path, capsys):
    path = tmp_path / "corrupt.jsonl"
    path.write_text('{"type":"stt","wait_ms":250}\n{"type":"turn_done","ttft_ms":760}\nbroken\n', encoding="utf-8")
    assert main(["replay", str(path)]) == 1
    captured = capsys.readouterr()
    assert "line 3" in captured.err
    assert not captured.out
