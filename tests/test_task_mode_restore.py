"""MCP run_task(mode=...) uses a per-task mode without changing the app's mode."""

from __future__ import annotations

import asyncio
from contextlib import suppress
from types import SimpleNamespace

import pytest

from freefall.config import Config
from freefall.server.session import Session


def local_session() -> Session:
    session = Session(Config(provider="openai:gpt-test", decider="fake", stt="fake"))
    session.modes = {"dry-run", "background", "drive", "guide"}
    session.require_key = lambda *_: None
    return session


def fake_brain(session: Session):
    return SimpleNamespace(cfg=SimpleNamespace(guide=False))


@pytest.mark.parametrize(
    ("app_mode", "task_mode"),
    [("background", "dry-run"), ("dry-run", "background"), ("background", "guide"), ("dry-run", "drive")],
)
def test_planner_task_mode_restores_after_completion(monkeypatch, app_mode, task_mode):
    async def run():
        session = local_session()
        session.mode = app_mode
        session.consent = True
        started, release = asyncio.Event(), asyncio.Event()
        seen = {}

        async def fake_plan(b, task, routine=None):
            seen["during"] = session.mode
            started.set()
            await release.wait()

        monkeypatch.setattr(session, "brain", lambda *a, **k: fake_brain(session))
        monkeypatch.setattr(session, "plan", fake_plan)
        try:
            await session.start("task", mode=task_mode)
            assert session.mode == task_mode
            await started.wait()
            assert seen == {"during": task_mode}
            release.set()
            await session.job
            assert session.mode == app_mode
        finally:
            await session.close()

    asyncio.run(run())


def test_planner_task_mode_restores_after_error_and_cancel(monkeypatch):
    async def run():
        session = local_session()
        session.mode = "background"
        started = asyncio.Event()

        async def failing_plan(b, task, routine=None):
            assert session.mode == "dry-run"
            started.set()
            raise RuntimeError("planner failed")

        monkeypatch.setattr(session, "brain", lambda *a, **k: fake_brain(session))
        monkeypatch.setattr(session, "plan", failing_plan)
        try:
            await session.start("failing task", mode="dry-run")
            await started.wait()
            with pytest.raises(RuntimeError, match="planner failed"):
                await session.job
            assert session.mode == "background"
        finally:
            await session.close()

        session = local_session()
        session.mode = "background"
        started = asyncio.Event()

        async def hanging_plan(b, task, routine=None):
            assert session.mode == "dry-run"
            started.set()
            await asyncio.Future()

        monkeypatch.setattr(session, "brain", lambda *a, **k: fake_brain(session))
        monkeypatch.setattr(session, "plan", hanging_plan)
        try:
            await session.start("cancelled task", mode="dry-run")
            await started.wait()
            session.job.cancel()
            with suppress(asyncio.CancelledError):
                await session.job
            assert session.mode == "background"
        finally:
            await session.close()

    asyncio.run(run())


def test_instant_task_mode_restores_after_completion(monkeypatch):
    async def run():
        session = local_session()
        session.mode = "background"
        started, release = asyncio.Event(), asyncio.Event()
        seen = {}

        async def fake_run_instant(task, intent, decider=None):
            seen["during"] = session.mode
            started.set()
            await release.wait()

        monkeypatch.setattr(session, "run_instant", fake_run_instant)
        try:
            session.start_instant("scroll down", SimpleNamespace(kind="scroll"), mode="dry-run")
            assert session.mode == "dry-run"
            await started.wait()
            assert seen == {"during": "dry-run"}
            release.set()
            await session.job
            assert session.mode == "background"
        finally:
            await session.close()

    asyncio.run(run())


def test_revoked_drive_consent_is_not_restored_after_a_task(monkeypatch):
    async def run():
        session = local_session()
        session.mode = "drive"
        session.consent = True
        started, release = asyncio.Event(), asyncio.Event()

        async def fake_plan(b, task, routine=None):
            started.set()
            await release.wait()

        async def revoke():
            await started.wait()
            session.consent = False
            session.mode = "dry-run"  # what client.state drive_consent=False does
            release.set()

        monkeypatch.setattr(session, "brain", lambda *a, **k: fake_brain(session))
        monkeypatch.setattr(session, "plan", fake_plan)
        try:
            await session.start("dry task", mode="background")
            await revoke()
            await session.job
            assert session.mode == "dry-run"
        finally:
            await session.close()

    asyncio.run(run())
