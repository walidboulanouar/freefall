"""Tests for action-effect feedback and the no-progress loop breaker."""

from __future__ import annotations

import asyncio
from io import BytesIO
from types import SimpleNamespace

from PIL import Image

from freefall.act.executor import Executor
from freefall.act.interrupt import KillSwitch
from freefall.brain.loop import NO_PROGRESS_TURNS_LIMIT, Brain, BrainConfig
from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.providers.base import StreamTiming
from freefall.safety.gate import SafetyGate
from freefall.types import Frame


def _png_bytes(color: tuple[int, int, int] = (20, 30, 40)) -> bytes:
    buf = BytesIO()
    Image.new("RGB", (64, 64), color).save(buf, format="PNG")
    return buf.getvalue()


class _FakeClock(SessionClock):
    def __init__(self):
        self._t = 100.0

    def now(self) -> float:
        self._t += 0.01
        return self._t


class _ScriptedProvider:
    name = "fake:loop-breaker"
    coordinate_space = "image"

    def __init__(self, lines_per_turn: list[str], on_turn=None):
        self._lines = lines_per_turn
        self._on_turn = on_turn
        self.turns = 0
        self.contexts: list[str] = []
        self.timing = StreamTiming()

    async def stream(self, messages, *, system="", images=(), **kw):
        self.turns += 1
        self.contexts.append(str(messages[-1].content))
        if self._on_turn is not None:
            self._on_turn(self.turns)
        idx = min(self.turns - 1, len(self._lines) - 1)
        yield self._lines[idx]


def _make_brain(provider, ring, *, dry_run: bool = False, guide: bool = False, max_turns: int = 10) -> Brain:
    clk = _FakeClock()
    ks = KillSwitch()
    return Brain(
        provider=provider,
        decider=None,
        ring=ring,
        executor=Executor(
            backend=SimpleNamespace(post=lambda *a, **kw: None), clock=clk, killswitch=ks, live=not dry_run
        ),
        clock=clk,
        gate=SafetyGate(decider=None, live=False),
        killswitch=ks,
        printer=lambda _: None,
        config=BrainConfig(dry_run=dry_run, guide=guide, max_turns=max_turns, max_seconds=30),
    )


def test_no_progress_loop_breaker_stops_jittered_actions():
    ring = FrameRing()
    ring.push(Frame(seq=1, t=100.0, width=64, height=64, jpeg=_png_bytes(), display=None))

    provider = _ScriptedProvider(
        [
            "click 10 10\n",
            "click 12 11\n",
            "press enter\n",
            "click 11 12\n",
            "click 13 10\n",
        ]
    )
    b = _make_brain(provider, ring, dry_run=False, max_turns=10)
    res = asyncio.run(b.run("Submit form"))

    assert res.status == "stuck"
    assert f"in {NO_PROGRESS_TURNS_LIMIT} turns in a row" in res.error
    assert "screen stayed unchanged" in res.stuck_reason
    assert provider.turns == NO_PROGRESS_TURNS_LIMIT
    assert "The screen did not change after your last actions (click 10 10)." in provider.contexts[1]


def test_screen_change_resets_no_progress_streak():
    ring = FrameRing()
    ring.push(Frame(seq=1, t=100.0, width=64, height=64, jpeg=_png_bytes((20, 30, 40)), display=None))

    def _on_turn(turn: int):
        if turn == 3:
            # Simulate the screen actually changing after turn 2's action.
            ring.push(Frame(seq=2, t=101.0, width=64, height=64, jpeg=_png_bytes((80, 90, 100)), display=None))

    provider = _ScriptedProvider(
        [
            "click 10 10\n",
            "click 12 11\n",
            "click 14 14\n",
            "click 15 15\n",
            'done "submitted"\n',
        ],
        on_turn=_on_turn,
    )
    b = _make_brain(provider, ring, dry_run=False, max_turns=10)
    res = asyncio.run(b.run("Submit form"))

    assert res.status in ("done", "unverified")
    assert res.summary == "submitted"
    assert provider.turns == 5
    assert b._no_progress_streak == 1


def test_dry_run_is_exempt_from_no_progress_loop_breaker():
    ring = FrameRing()
    ring.push(Frame(seq=1, t=100.0, width=64, height=64, jpeg=_png_bytes(), display=None))

    provider = _ScriptedProvider(
        [
            "click 10 10\n",
            "click 12 11\n",
            "click 14 12\n",
            "click 16 13\n",
            'done "dry run complete"\n',
        ]
    )
    b = _make_brain(provider, ring, dry_run=True, max_turns=10)
    res = asyncio.run(b.run("Preview clicks"))

    assert res.status == "done"
    assert res.summary == "dry run complete"
