"""Live act: Return, Space or spaced text right after a click waits for the
client's focus report, so the safety gate can name the focused element
instead of asking (and timing out while the user talks)."""

import asyncio
import time
from contextlib import contextmanager
from types import SimpleNamespace

from freefall.live import agent as live_agent
from freefall.live.agent import LiveAgent
from freefall.live.resolve import Found
from freefall.server import dispatch


class _Session:
    """What tool_act touches: one acting turn, live_act, and the client state
    that dispatch keeps (state, state_t, focus_moved_t)."""

    def __init__(self, report_after_s):
        self.report_after_s = report_after_s
        self.state, self.state_t, self.focus_moved_t = {}, 0.0, 0.0
        self.clock = SimpleNamespace(now=time.monotonic)
        self.ring = SimpleNamespace(newest=lambda: None)
        self.seen = []  # (line, a fresh focus report existed when it ran)
        self._tasks = set()

    @contextmanager
    def live_turn(self):
        yield True

    def fresh_report(self):
        return self.state_t >= self.focus_moved_t + dispatch.FOCUS_REPORT_LAG_S and isinstance(
            self.state.get("ax_focus"), dict
        )

    async def live_act(self, lines):
        line = lines[0]
        self.seen.append((line, self.fresh_report()))
        if line.startswith("click"):
            self.focus_moved_t = time.monotonic()
            self.state = {}

            async def report():
                await asyncio.sleep(self.report_after_s)
                self.state = {"ax_focus": {"role": "AXTextField", "title": "Address and search bar"}}
                self.state_t = time.monotonic()

            t = asyncio.create_task(report())
            self._tasks.add(t)
        return [line + " (ok)"]


def _agent(session):
    a = LiveAgent.__new__(LiveAgent)
    a.s = session
    a.act_lock = asyncio.Lock()
    a.denials = 0
    a.closed = False
    a.last_act_t = None
    a.refs = {"t1": Found(x=100, y=40, label="Address and search bar", via="ax", ms=0.0)}
    return a


def test_return_after_a_click_waits_for_the_focus_report():
    s = _Session(report_after_s=dispatch.FOCUS_REPORT_LAG_S + 0.1)
    result = asyncio.run(_agent(s).tool_act(["click @t1", 'type "narnia trailer"', "press enter"]))
    assert result["ok"]
    assert s.seen[1] == ('type "narnia trailer"', True)
    assert s.seen[2] == ("press enter", True)


def test_no_report_runs_the_line_anyway_after_the_wait(monkeypatch):
    monkeypatch.setattr(live_agent, "FOCUS_WAIT_S", 0.2, raising=False)
    s = _Session(report_after_s=60)
    t0 = time.monotonic()
    result = asyncio.run(_agent(s).tool_act(["click @t1", "press enter"]))
    assert result["ok"] and s.seen[1] == ("press enter", False)  # the gate asks, as before
    assert time.monotonic() - t0 < 1.5


def test_lines_that_do_not_need_focus_do_not_wait():
    s = _Session(report_after_s=60)
    t0 = time.monotonic()
    asyncio.run(_agent(s).tool_act(["click @t1", 'type "narnia"', "press cmd+a"]))
    assert time.monotonic() - t0 < 0.5


def test_needs_focus_lines():
    from freefall.live.agent import needs_focus

    assert needs_focus("press enter") and needs_focus("press space") and needs_focus('type "a b"')
    assert not needs_focus('type "ab"') and not needs_focus("press cmd+a") and not needs_focus('open "Notes"')


def test_lag_matches_the_gate():
    assert getattr(live_agent, "FOCUS_REPORT_LAG_S", None) == dispatch.FOCUS_REPORT_LAG_S
