"""MCP clients need to distinguish a completed simulation from an acting run."""

import asyncio
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock

from freefall.config import Config
from freefall.server.session import Session
from freefall.types import Frame
from test_task_list import scripted


def with_session(body):
    async def run():
        s = Session(Config(provider="fake:scripted", decider="fake"))
        s.capture = SimpleNamespace(stop=Mock())
        s.ring.push(Frame(b"\xff\xd8jpeg", 64, 40, s.clock.now()))
        s.emit = AsyncMock()
        s.modes.add("guide")
        try:
            await body(s)
        finally:
            await s.close()

    asyncio.run(run())


def test_completed_dry_run_keeps_its_mode_after_the_session_switches():
    async def body(s):
        scripted(s, ["done"], [])
        started = await s.call("run_task", text="Prepare a draft")
        tid = started["task_id"]
        await s.job
        await s.call("set_mode", mode="guide")
        status = await s.call("task_status", id=tid)
        assert status["outcome"] == "completed"
        assert status["mode"] == "dry-run"
        assert started["mode"] == "dry-run"
        assert (await s.call("tasks")) == [status]
        observation = await s.call("observe")
        assert observation["mode"] == "guide" and observation["tasks"] == [status]
        assert "mode" not in s.describe(s.tasks.get(tid))  # app's task.updated schema

    with_session(body)


def test_list_reports_mode_only_when_each_task_starts():
    async def body(s):
        scripted(s, ["done", "done"], [])
        started = await s.call("run_task", text="1. Prepare a draft\n2. Check the draft", mode="guide")
        first, second = started["list"]
        queued = await s.call("task_status", id=second)
        await s.list_job
        assert started["task_id"] == first and started["mode"] == "guide"
        assert queued["state"] == "queued" and queued["mode"] is None
        assert (await s.call("task_status", id=second))["mode"] == "guide"

    with_session(body)


def test_instant_command_and_reactivation_report_the_latest_run():
    async def body(s):
        started = await s.call("run_task", text="scroll down")
        tid = started["task_id"]
        await s.job
        assert (await s.call("task_status", id=tid))["mode"] == "dry-run"
        scripted(s, ["done"], [])
        await s.start("scroll down", mode="guide", key=tid, user=True)
        await s.job
        assert (await s.call("task_status", id=tid))["mode"] == "guide"

    with_session(body)
