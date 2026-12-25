"""Tests for mid-task live steering across Brain, Session, and LiveAgent."""

from __future__ import annotations

import asyncio
from io import BytesIO
from types import SimpleNamespace

from PIL import Image

from freefall.act.executor import Executor
from freefall.act.interrupt import KillSwitch
from freefall.brain.loop import Brain, BrainConfig
from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.live.agent import LIVE_PROMPT, TOOLS, LiveAgent
from freefall.live.fake import FakeLiveBackend
from freefall.providers.base import StreamTiming
from freefall.safety.gate import SafetyGate
from freefall.tasks import TaskStore
from freefall.types import Frame


def _png_bytes() -> bytes:
    buf = BytesIO()
    Image.new("RGB", (64, 64), (20, 30, 40)).save(buf, format="PNG")
    return buf.getvalue()


class _FakeClock(SessionClock):
    def __init__(self):
        self._t = 100.0

    def now(self) -> float:
        self._t += 0.01
        return self._t


class _SteeredProvider:
    name = "fake:steered"
    coordinate_space = "image"

    def __init__(self, on_turn1):
        self.turns = 0
        self.contexts: list[str] = []
        self.on_turn1 = on_turn1
        self.timing = StreamTiming()

    async def stream(self, messages, *, system="", images=(), **kw):
        self.turns += 1
        self.contexts.append(str(messages[-1].content))
        if self.turns == 1:
            yield 'say "working on initial plan"\n'
            self.on_turn1()
            await asyncio.sleep(0)
            yield 'say "should be interrupted"\n'
        else:
            yield 'done "completed steered plan"\n'


def test_brain_steer_redirects_without_takeover():
    ring = FrameRing()
    ring.push(Frame(seq=1, t=100.0, width=64, height=64, jpeg=_png_bytes(), display=None))

    brain_holder: list[Brain] = []
    provider = _SteeredProvider(on_turn1=lambda: brain_holder[0].steer("use Firefox instead"))
    clk = _FakeClock()
    ks = KillSwitch()
    b = Brain(
        provider=provider,
        decider=None,
        ring=ring,
        executor=Executor(backend=SimpleNamespace(post=lambda *a, **kw: None), clock=clk, killswitch=ks),
        clock=clk,
        gate=SafetyGate(decider=None, live=False),
        killswitch=ks,
        printer=lambda _: None,
        config=BrainConfig(dry_run=True, max_turns=4, max_seconds=10),
    )
    brain_holder.append(b)

    res = asyncio.run(b.run("Open browser"))
    assert res.status == "done", (res.status, res.summary, res.error)
    assert res.summary == "completed steered plan"
    assert b.takeovers == 0
    assert provider.turns == 2
    assert "User steered mid-task: use Firefox instead" in provider.contexts[1]
    assert not b.steer("   ")


def test_session_steer_requires_active_task_and_notes():
    from freefall.config import Config
    from freefall.server.session import Session

    async def _send(_):
        return None

    ws = SimpleNamespace(send=_send)

    async def _run():
        s = Session(Config(), ws)
        empty = await s.steer("   ")
        assert empty == {"ok": False, "error": "steer needs text"}

        inactive = await s.steer("switch tab")
        assert inactive == {"ok": False, "error": "no active task to steer"}

        t = s.tasks.add("Export report")
        steered_calls: list[str] = []

        class _StubBrain:
            def steer(self, text: str) -> bool:
                steered_calls.append(text)
                return True

        s.planning = _StubBrain()
        s.current = t.id
        res = await s.steer("save as CSV")
        assert res == {"ok": True, "task_id": t.id, "steered": "save as CSV"}
        assert steered_calls == ["save as CSV"]
        assert "Steered: save as CSV" in s.tasks.notes(t.id)

    asyncio.run(_run())


def test_live_agent_tool_task_steer_and_schema():
    task_tool = next(t for t in TOOLS if t.name == "task")
    assert "steer" in task_tool.parameters["properties"]["op"]["enum"]
    assert '"steer"' in LIVE_PROMPT

    calls: list[str] = []

    async def _steer(text: str) -> dict:
        calls.append(text)
        return {"ok": True, "task_id": 7, "steered": text}

    fake_session = SimpleNamespace(
        clock=SessionClock(),
        ring=FrameRing(),
        tasks=TaskStore(),
        steer=_steer,
        stop=lambda: asyncio.sleep(0),
        describe=lambda t: {},
        emit=lambda *a, **kw: asyncio.sleep(0),
    )
    agent = LiveAgent(fake_session, FakeLiveBackend(), None, None)
    res = asyncio.run(agent.tool_task(op="steer", text="use dark mode"))
    assert res == {"ok": True, "task_id": 7, "steered": "use dark mode"}
    assert calls == ["use dark mode"]
