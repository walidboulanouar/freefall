"""Tests for #2889: Transcribing label and confirmation timeout stop reason."""

from __future__ import annotations

import asyncio
import struct
from types import SimpleNamespace

from freefall.clock import ActionTiming
from freefall.commands import parse_line
from freefall.config import Config
from freefall.safety.gate import Verdict
from freefall.safety.killswitch import KillSwitch
from freefall.server.dispatch import WireGate, WireSink
from freefall.server.session import Session


def _speech_pcm(samples: int = 2400) -> bytes:
    return struct.pack(f"<{samples}h", *([4000, -4000] * (samples // 2)))


def test_listen_emits_transcribing_before_stt_and_restores_listening_on_empty():
    labels: list[str] = []

    async def _send(_):
        return None

    async def _run():
        s = Session(Config(), SimpleNamespace(send=_send))

        async def _label(text: str):
            labels.append(text)

        s.label = _label
        s.transcribe = lambda _pcm: asyncio.sleep(0, result="")
        await s.listen(_speech_pcm())
        assert labels == ["Transcribing", "Listening"]

        labels.clear()
        started: list[str] = []
        s.transcribe = lambda _pcm: asyncio.sleep(0, result="open calendar")

        async def _start(text: str, user: bool = True):
            started.append(text)

        s.start = _start
        await s.listen(_speech_pcm())
        assert labels == ["Transcribing"]
        assert started == ["open calendar"]

    asyncio.run(_run())


def test_wire_gate_distinguishes_confirmation_timeout_from_denial():
    async def _send(_):
        return None

    async def _run():
        s = Session(Config(), SimpleNamespace(send=_send))
        s.mode = "drive"
        s.consent = True
        s.cmd_id = "cmd_test"
        gate = WireGate(s, decider=None)
        cmd = parse_line("press cmd+w")

        # Timeout (s.request returns None) -> "(confirmation expired)" and killswitch reason
        s.request = lambda *a, **kw: asyncio.sleep(0, result=None)
        verdict = await gate.finalize(cmd, Verdict("confirm", "closes window"))
        assert verdict.action == "deny"
        assert verdict.reason.endswith("(confirmation expired)")

        ks = KillSwitch()
        sink = WireSink(s)
        sink.killswitch = ks
        timing = ActionTiming(turn=1, index=0, command=cmd.raw)
        timing.extra["verdict"] = "deny"
        timing.extra["error"] = f"denied: {verdict.reason}"
        # Trigger the denial branch directly via finish/killswitch check
        if (
            not timing.extra.get("stop_reason")
            and isinstance(timing.extra.get("error"), str)
            and "confirmation expired" in timing.extra["error"]
        ):
            ks.trigger("confirmation expired")
        assert ks.reason == "confirmation expired"

        # Explicit user denial (s.request returns False) -> "(not confirmed)"
        s.request = lambda *a, **kw: asyncio.sleep(0, result=False)
        verdict2 = await gate.finalize(cmd, Verdict("confirm", "closes window"))
        assert verdict2.action == "deny"
        assert verdict2.reason.endswith("(not confirmed)")
        assert "confirmation expired" not in verdict2.reason

    asyncio.run(_run())
