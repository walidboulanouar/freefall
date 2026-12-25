"""Hands-free voice confirmation during Live mode and close/quit instant commands.

Offline only: uses a fake clock, fake live backend, and mocked emits. No real
audio, network, screen capture, or input injection.
"""

from __future__ import annotations

import asyncio
from contextlib import contextmanager
from types import SimpleNamespace
from unittest.mock import AsyncMock

import pytest

from brain_host import as_brain_host
from freefall import instant
from freefall.commands import parse_line
from freefall.config import Config
from freefall.live.agent import LiveAgent, NOT_PLAYING, OUT_RATE
from freefall.live.base import LiveEvent
from freefall.live.confirm import (
    CONFIRM_PROMPT_REPLY,
    CONFIRM_SETTLE_S,
    CONFIRM_STALE_WINDOW_S,
    TTS_ECHO_GUARD_S,
    PendingConfirm,
    act_lines_need_confirm,
    classify_confirm_reply,
    is_hard_stop,
    sanitize_confirm_reply,
)
from freefall.safety.gate import SafetyGate
from freefall.server.session import Session


class FakeClock:
    def __init__(self, t: float = 10.0) -> None:
        self.t = t

    def now(self) -> float:
        return self.t


class DummyBackend:
    name = "fake:confirm"
    model = "confirm"
    max_fps = 1.0
    audio_rate = 24_000
    prefers_crops = False
    full_duplex = True


class HarnessSession:
    def __init__(self, t: float = 10.0) -> None:
        self.clock = FakeClock(t)
        self.platform = "macos"
        self.active_confirm: PendingConfirm | None = None
        self.last_confirm_end_at: float | None = None
        self.pending: dict[str, asyncio.Future[bool]] = {}
        self.resolved: list[tuple[str, bool, str]] = []
        self.emit = AsyncMock()
        self.emit_media = AsyncMock()
        self.stop = AsyncMock()

    def open_confirm(self, cid: str = "c1", summary: str = "press cmd+w") -> None:
        self.active_confirm = PendingConfirm(confirm_id=cid, shown_at=self.clock.now(), summary=summary)

    def resolve_confirm(self, confirm_id: str, approved: bool, source: str = "voice") -> bool:
        cur = self.active_confirm
        if cur is None or cur.confirm_id != confirm_id:
            return False
        self.active_confirm = None
        self.last_confirm_end_at = self.clock.now()
        self.resolved.append((confirm_id, approved is True, source))
        return True

    @contextmanager
    def live_turn(self):
        yield True


def _agent(t: float = 10.0, *, duplex: bool = True, speak: bool = True) -> tuple[LiveAgent, HarnessSession]:
    s = HarnessSession(t)
    b = DummyBackend()
    b.full_duplex = duplex
    a = LiveAgent(s, b, None, None, speak=speak)
    return a, s


def _pcm(seconds: float) -> bytes:
    return b"\x00\x00" * int(OUT_RATE * seconds)


def _emitted(s: HarnessSession, kind: str) -> list[dict]:
    return [c.kwargs for c in s.emit.await_args_list if c.args == (kind,)]


# ------------------------------------------------------------ classifier


@pytest.mark.parametrize(
    "text",
    [
        "confirm",
        "Confirm.",
        "please confirm",
        "Hey Freefall, confirm please!",
        "confirmed",
        "confirm it",
        "confirm that",
        "confirm close",
        "confirm quit",
        "yes",
        "yes confirm",
        "yeah",
        "yep",
        "yup",
        "approve",
        "proceed",
        "go ahead",
        "do it",
        "run it",
        "confirm confirm",
        "yes yes yes",
    ],
)
def test_classify_confirm_reply_approves(text):
    assert classify_confirm_reply(text) is True


@pytest.mark.parametrize(
    "text",
    [
        "cancel",
        "no",
        "nope",
        "nah",
        "don't confirm",
        "do not confirm",
        "don't approve",
        "don't close it",
        "don't quit it",
        "not now",
        "skip",
        "skip it",
        "deny",
        "decline",
        "reject",
        "stop",
        "stop it",
        "abort",
        "halt",
        "freeze",
        "no no",
        "cancel cancel",
        "arrête",
        "annule",
    ],
)
def test_classify_confirm_reply_declines(text):
    assert classify_confirm_reply(text) is False


@pytest.mark.parametrize(
    "text",
    [
        "",
        "   ",
        "confirm?",
        "yes?",
        "no?",
        "what does confirm mean",
        "confirm the email",
        "please",
        "open Safari",
        "[BLANK_AUDIO]",
        "(coughing)",
        "confirm no",
        CONFIRM_PROMPT_REPLY,
    ],
)
def test_classify_confirm_reply_ignores_non_exact_and_trigger_free_prompt(text):
    assert classify_confirm_reply(text) is None


@pytest.mark.parametrize(
    "text", ["stop", "stop it", "stop now", "stop that", "stop stop", "abort", "halt", "freeze", "please stop."]
)
def test_is_hard_stop_true(text):
    assert is_hard_stop(text) is True


@pytest.mark.parametrize(
    "text",
    [
        "cancel",
        "no",
        "don't confirm",
        "don't close it",
        "not now",
        "skip",
        "never mind",
        "confirm",
        "stop the timer",
        "stop?",
    ],
)
def test_is_hard_stop_false(text):
    assert is_hard_stop(text) is False


def test_act_lines_need_confirm_and_sanitize():
    assert act_lines_need_confirm(["press cmd+w"], "macos") is True
    assert act_lines_need_confirm(["press cmd+q"], "macos") is True
    assert act_lines_need_confirm(["press cmd+shift+q"], "macos") is True
    assert act_lines_need_confirm(["press rightcmd+w"], "macos") is True
    assert act_lines_need_confirm(["press cmd+t"], "macos") is False
    assert act_lines_need_confirm(['type "press cmd+w"'], "macos") is False
    assert act_lines_need_confirm(["press alt+f4"], "windows") is True
    assert act_lines_need_confirm(["press control+w"], "linux") is True
    assert act_lines_need_confirm(["press control+q"], "linux") is True
    assert act_lines_need_confirm(["press control+t"], "windows") is False

    assert sanitize_confirm_reply("Closing now, confirm?", ["press cmd+w"], "macos") == CONFIRM_PROMPT_REPLY
    assert sanitize_confirm_reply("Opening tab.", ["press cmd+t"], "macos") == "Opening tab."


# ------------------------------------------------------------ Session tracking


def test_session_resolve_confirm_and_client_race():
    async def run():
        s = Session(Config(provider="fake:scripted", decider="local", grounder=""))
        s.emit = AsyncMock()
        task = asyncio.create_task(s.request("cid1", "confirm.request", 5.0, confirm_id="cid1", summary="press cmd+w"))
        await asyncio.sleep(0)
        assert s.active_confirm is not None and s.active_confirm.confirm_id == "cid1"
        assert s.resolve_confirm("wrong", True, source="voice") is False
        assert s.resolve_confirm("cid1", True, source="voice") is True
        assert s.resolve_confirm("cid1", False, source="voice") is False
        assert await task is True
        assert s.active_confirm is None and s.last_confirm_end_at is not None

        task2 = asyncio.create_task(s.request("cid2", "confirm.request", 5.0, confirm_id="cid2", summary="press cmd+q"))
        await asyncio.sleep(0)
        s.resolve("cid2", False)
        assert s.resolve_confirm("cid2", True, source="voice") is False
        assert await task2 is False
        assert s.active_confirm is None

    asyncio.run(run())


# ------------------------------------------------------------ LiveAgent


def test_live_agent_approves_confirm_without_emitting_activity():
    async def run():
        a, s = _agent(10.0)
        s.open_confirm("c1")
        s.clock.t = 10.0 + CONFIRM_SETTLE_S + 0.1
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("activity", active=False))  # OpenAI/Fake ordering
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))

        assert s.resolved == [("c1", True, "voice")]
        assert _emitted(s, "live.activity") == []
        assert _emitted(s, "live.transcript")[-1]["text"] == "Confirmed."
        s.stop.assert_not_awaited()

    asyncio.run(run())


@pytest.mark.parametrize(
    "phrase", ["cancel", "no", "don't confirm", "don't approve", "don't close it", "don't quit it", "not now", "skip"]
)
def test_live_agent_declines_keep_live_active(phrase):
    async def run():
        a, s = _agent(10.0, duplex=False)
        s.open_confirm("c1")
        s.clock.t = 10.2
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text=phrase, final=True))

        assert s.resolved == [("c1", False, "voice")]
        assert a.heard_stop is False
        s.stop.assert_not_awaited()
        assert _emitted(s, "live.transcript")[-1]["text"] == "Cancelled."

    asyncio.run(run())


@pytest.mark.parametrize("started_at", [9.5, None])
def test_hard_stop_checked_before_shown_at_and_pauses_live(started_at):
    async def run():
        a, s = _agent(10.0, duplex=False)
        s.open_confirm("c1")
        if started_at is not None:
            s.clock.t = started_at
            await a._on_event(LiveEvent("activity", active=True))
            s.clock.t = 10.2
        await a._on_event(LiveEvent("transcript_in", text="stop", final=True))

        assert s.resolved == [("c1", False, "voice")]
        assert a.heard_stop is True
        s.stop.assert_awaited_once()

    asyncio.run(run())


def test_soft_decline_before_prompt_is_ignored():
    async def run():
        a, s = _agent(10.0)
        s.clock.t = 9.8
        await a._on_event(LiveEvent("activity", active=True))
        s.clock.t = 10.0
        s.open_confirm("c1")
        s.clock.t = 10.3
        await a._on_event(LiveEvent("transcript_in", text="no", final=True))

        assert s.resolved == [] and s.active_confirm is not None
        s.stop.assert_not_awaited()

    asyncio.run(run())


def test_approve_too_soon_or_without_start_time_is_ignored():
    async def run():
        a, s = _agent(10.0)
        s.open_confirm("c1")
        s.clock.t = 10.0 + CONFIRM_SETTLE_S - 0.1
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))
        assert s.resolved == [] and s.active_confirm is not None

        # Without a preceding activity(active=True), approval fails closed.
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))
        assert s.resolved == [] and s.active_confirm is not None

    asyncio.run(run())


def test_tts_echo_guard_and_barge_in_flush_cap():
    async def run():
        a, s = _agent(0.0, duplex=True, speak=True)
        # 10s of queued agent voice sets _tts_safe_after far ahead.
        await a._on_event(LiveEvent("audio_out", audio=_pcm(10.0)))
        assert a._tts_safe_after == pytest.approx(10.0 + TTS_ECHO_GUARD_S)

        # Confirmation opens while TTS guard is active: echo approval is blocked.
        s.clock.t = 2.0
        s.open_confirm("c1")
        s.clock.t = 3.0
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))
        assert s.resolved == [] and s.active_confirm is not None
        assert "speaking stops" in _emitted(s, "live.transcript")[-1]["text"]

        # Clear confirm and trigger a non-confirm barge-in flush at t=3.5:
        # stale _tts_safe_after is capped to 3.5 + TTS_ECHO_GUARD_S.
        s.active_confirm = None
        s.clock.t = 3.5
        await a._on_event(LiveEvent("activity", active=True))
        assert a.playing_until == NOT_PLAYING
        assert a._tts_safe_after == pytest.approx(3.5 + TTS_ECHO_GUARD_S)

        # A later confirmation prompt is NOT locked out by the discarded 10s TTS.
        s.clock.t = 4.0
        s.open_confirm("c2")
        s.clock.t = 4.0 + CONFIRM_SETTLE_S + 0.1
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))
        assert s.resolved == [("c2", True, "voice")]

    asyncio.run(run())


def test_interrupted_caps_tts_safe_after():
    async def run():
        a, s = _agent(0.0, duplex=False, speak=True)
        await a._on_event(LiveEvent("audio_out", audio=_pcm(8.0)))
        s.clock.t = 1.0
        await a._on_event(LiveEvent("interrupted"))
        assert a.playing_until == NOT_PLAYING
        assert a._tts_safe_after == pytest.approx(1.0 + TTS_ECHO_GUARD_S)

    asyncio.run(run())


def test_confirm_hold_prevents_barge_in_from_cancelling_pending_tool():
    async def run():
        a, s = _agent(10.0, duplex=True)
        cancelled = asyncio.Event()

        async def waiter():
            try:
                await asyncio.Future()
            except asyncio.CancelledError:
                cancelled.set()
                raise

        task = asyncio.create_task(waiter())
        a._tool_tasks["call1"] = task
        await asyncio.sleep(0)
        s.open_confirm("c1")
        await a._on_event(LiveEvent("activity", active=True))
        await asyncio.sleep(0)
        assert not cancelled.is_set() and not task.done()
        task.cancel()
        with pytest.raises(asyncio.CancelledError):
            await task

    asyncio.run(run())


def test_stale_confirm_reply_after_close_and_unrecognized_speech():
    async def run():
        a, s = _agent(10.0)
        s.open_confirm("c1")
        s.clock.t = 10.7
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text="what does confirm mean?", final=True))
        assert s.resolved == [] and s.active_confirm is not None
        assert _emitted(s, "live.transcript")[-1]["text"] == CONFIRM_PROMPT_REPLY

        # Prompt closes while STT is in flight for a confirm reply.
        await a._on_event(LiveEvent("activity", active=True))
        s.active_confirm = None
        s.last_confirm_end_at = 10.8
        s.clock.t = 10.8 + CONFIRM_STALE_WINDOW_S - 0.1
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))
        assert _emitted(s, "live.transcript")[-1]["text"] == "Prompt already closed."

    asyncio.run(run())


def test_confirm_handled_flag_skips_spoken_stop():
    async def run():
        a, s = _agent(10.0, duplex=True)
        await a._on_event(LiveEvent("transcript_in", text="cancel", final=True, args={"confirm_handled": True}))
        s.stop.assert_not_awaited()
        assert a.heard_stop is False
        assert _emitted(s, "live.transcript")[-1] == {"role": "user", "text": "cancel", "final": True}

    asyncio.run(run())


def test_confirm_handled_final_resets_utterance_snapshot():
    async def run():
        a, s = _agent(10.0, duplex=True)
        s.open_confirm("c1")
        s.clock.t = 10.7
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True, args={"confirm_handled": True}))
        assert a._utterance_start_t is None
        assert a._utterance_confirm_id is None
        assert a._utterance_tts_overlap is False

        # Much later, without a new activity event, "yes" is NOT treated as stale.
        s.active_confirm = None
        s.last_confirm_end_at = 10.7
        s.clock.t = 25.0
        await a._on_event(LiveEvent("transcript_in", text="yes", final=True))
        assert _emitted(s, "live.transcript")[-1] == {"role": "user", "text": "yes", "final": True}

    asyncio.run(run())


@pytest.mark.parametrize("noise", ["", "   ", "[BLANK_AUDIO]", "(coughing)"])
def test_confirm_ignores_empty_and_noise_only_transcripts(noise):
    async def run():
        a, s = _agent(10.0)
        s.open_confirm("c1")
        s.clock.t = 10.7
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text=noise, final=True))
        assert s.resolved == [] and s.active_confirm is not None
        assert _emitted(s, "live.transcript") == []

    asyncio.run(run())


def test_late_cancel_after_prompt_close_keeps_live_active_while_late_stop_pauses():
    async def run():
        a, s = _agent(10.0, duplex=True)
        s.open_confirm("c1")
        s.clock.t = 10.7
        await a._on_event(LiveEvent("activity", active=True))
        s.active_confirm = None
        s.last_confirm_end_at = 10.8
        s.clock.t = 10.9
        await a._on_event(LiveEvent("transcript_in", text="cancel", final=True))
        assert _emitted(s, "live.transcript")[-1]["text"] == "Prompt already closed."
        assert a.heard_stop is False
        s.stop.assert_not_awaited()

        # A hard "stop" after the prompt closes still pauses Live.
        s.clock.t = 11.0
        await a._on_event(LiveEvent("activity", active=True))
        await a._on_event(LiveEvent("transcript_in", text="stop", final=True))
        assert a.heard_stop is True
        s.stop.assert_awaited_once()

    asyncio.run(run())


# ------------------------------------------------------------ instant close/quit


@pytest.mark.parametrize(
    "text, platform, expected_keys",
    [
        ("close window", "macos", ("cmd", "w")),
        ("please close this tab.", "macos", ("cmd", "w")),
        ("shut the current window", "macos", ("cmd", "w")),
        ("quit app", "macos", ("cmd", "q")),
        ("quit this application", "macos", ("cmd", "q")),
        ("close window", "windows", ("control", "w")),
        ("close tab", "linux", ("control", "w")),
        ("quit this app", "windows", ("alt", "f4")),
        ("quit app", "linux", ("alt", "f4")),
    ],
)
def test_instant_close_quit_routes_through_safety_gate(monkeypatch, text, platform, expected_keys):
    as_brain_host(monkeypatch, platform)
    intent = instant.match(text, platform=platform)
    assert intent == instant.Intent("press", keys=expected_keys)
    line = instant.plan(intent, 1280, 800)[0]
    gate = SafetyGate(platform=platform, confirmations=False)
    verdict = gate.rule_check(parse_line(line))
    assert verdict is not None and verdict.action == "confirm"


@pytest.mark.parametrize(
    "text",
    [
        "close window?",
        "close window (not yet)",
        "close window [later]",
        "close window *laughs*",
        "close the window and save",
        "quit app and reopen",
        "quit app (later)",
        "quit Chrome",
    ],
)
def test_instant_close_quit_rejects_ambiguous_or_named_phrases(text):
    assert instant.match(text, platform="macos") is None


def test_instant_stays_lightweight_without_importing_live():
    import subprocess
    import sys

    code = (
        "import sys, freefall.instant; "
        "assert 'PIL' not in sys.modules; "
        "assert 'freefall.live.agent' not in sys.modules; "
        "assert 'freefall.safety.gate' not in sys.modules"
    )
    subprocess.run([sys.executable, "-c", code], check=True)


def test_instant_quoted_close_window_stays_type_intent():
    assert instant.match('type "close window"', platform="macos") == instant.Intent("type", text="close window")


def test_session_instant_close_window_emits_confirm_request(monkeypatch):
    as_brain_host(monkeypatch, "macos")

    async def run():
        s = Session(Config(provider="fake:scripted", decider="local", grounder=""))
        s.mode = "drive"
        s.modes = {"dry-run", "drive"}
        s.consent = True
        s.platform = "macos"
        events: list[dict] = []

        async def send(raw):
            ev = __import__("json").loads(raw)
            events.append(ev)
            if ev["type"] == "confirm.request":
                assert s.active_confirm is not None
                assert s.resolve_confirm(ev["data"]["confirm_id"], False, source="voice") is True

        s.ws = SimpleNamespace(send=send)
        from test_server import frame

        await s.receive(frame())
        await s.start("close this window", user=True)
        await asyncio.wait_for(s.job, timeout=3.0)
        assert any(e["type"] == "confirm.request" for e in events)
        assert not any(e["type"] == "computer.commands" for e in events)
        await s.close()

    asyncio.run(run())


def test_final_confirm_transcript_resets_user_text_before_next_partial():
    async def run():
        a, s = _agent(t=10.0, duplex=False)
        s.open_confirm("cid-reset", "quit Safari")
        s.clock.t = 12.0
        await a._on_event(LiveEvent("transcript_in", text="confirm", final=True))
        assert a.user_text == ""
        await a._on_event(LiveEvent("transcript_in", text="open notes", final=False))
        user_calls = [
            c.kwargs for c in s.emit.call_args_list if c.args[0] == "live.transcript" and c.kwargs.get("role") == "user"
        ]
        assert user_calls[-1]["text"] == "open notes"

    asyncio.run(run())
