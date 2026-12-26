"""Let speech finish while the first planner call is still blocked."""

import asyncio
from types import SimpleNamespace
from unittest.mock import AsyncMock

import pytest

from freefall import audio, cli, providers
from freefall.brain import Brain
from freefall.capture import backends, displays
from freefall.capture.capturer import Capturer
from freefall.config import Config
from freefall.providers.fake import FakeProvider
from freefall.tasks import TaskStore
from freefall.types import DisplayGeometry, Frame


@pytest.mark.parametrize("fast_path", [True, False])
@pytest.mark.parametrize("outcome", ["done", "asked", "error", "timeout", "denied", "capture loss"])
def test_continuous_requests_while_planning(monkeypatch, tmp_path, outcome, fast_path):
    async def run():
        planning, heard = asyncio.Event(), asyncio.Event()
        capture_lost = None
        words = ["open calendar", "nice weather", "scroll down", "scroll down"]
        stt = SimpleNamespace(name="fake", transcribe=AsyncMock(side_effect=words))

        async def chunks(*args, **kwargs):
            for i in range(len(words)):
                if i == 1:
                    await planning.wait()
                yield b"\x40\x1f" * 1600, 16000
                yield bytes(16000), 16000
            heard.set()

        # A second planner turn makes any leaked follow-ups visible in the prompt.
        first = 'say "Which calendar?"\n' if outcome == "asked" else 'hold shift\nnote "calendar note"\n'
        # The second request explicitly finishes its task before returning success.
        done = 'done "ok"\n'
        provider = FakeProvider(script=[first, done, "task done 2\n" + done, done])
        stream = provider.stream
        prompts = []

        async def blocked(messages, **kwargs):
            prompts.append(messages[1].content)
            planning.set()
            await heard.wait()
            if outcome == "error":
                raise ValueError("planner failed")
            if outcome == "capture loss":
                assert capture_lost is not None
                capture_lost()
            if outcome in ("timeout", "capture loss"):
                try:
                    await asyncio.Future()
                except asyncio.CancelledError:
                    # A late success cannot allow the next queued request.
                    yield 'done "late"\n'
                    return
            async for part in stream(messages, **kwargs):
                yield part

        calls = []
        original = Brain.run

        async def record(brain, task, **kwargs):
            assert not brain.gate.held and not brain.confirmed
            assert brain.gate.fast_path is fast_path
            calls.append(("start", task))
            result = await original(brain, task, **kwargs)
            calls.append(("end", result.status))
            return result

        def capture(c):
            nonlocal capture_lost
            capture_lost = c.on_capture_lost
            c.ring.push(Frame(b"\xff\xd8jpeg", 640, 480, c.clock.now(), display=c.display))
            return c

        provider.stream = blocked
        monkeypatch.setattr(providers, "get_provider", lambda *_: provider)
        monkeypatch.setattr(Brain, "run", record)
        monkeypatch.setattr(displays, "pick_display", lambda _: DisplayGeometry(1, 0, 0, 640, 480, 1, True))
        monkeypatch.setattr(displays, "cursor_position", lambda: (0, 0))
        monkeypatch.setattr(backends, "make_backend", lambda *_: SimpleNamespace(name="fake"))
        monkeypatch.setattr(Capturer, "start", capture)
        monkeypatch.setattr(audio, "wav_chunks", chunks)
        monkeypatch.setattr(audio, "make_stt", lambda *_: stt)
        if outcome == "denied":
            from freefall.safety.gate import SafetyGate, Verdict

            monkeypatch.setattr(SafetyGate, "finalize", AsyncMock(return_value=Verdict("deny", "declined")))
        args = cli.build_parser().parse_args(["run", "--loop", "--voice-file", "fixture.wav", "--no-tap"])
        cfg = Config(provider="fake:demo", decider="local", data_dir=str(tmp_path), runs_dir=str(tmp_path))
        cfg.risk_fast_path = fast_path
        if outcome == "timeout":
            cfg.max_seconds = 0.1
        rc = await cli._run_async(args, cfg)
        continues = outcome in ("done", "asked", "error")
        expected = [words[0]] + (words[2:] if continues else [])
        assert [text for event, text in calls if event == "start"] == expected
        if outcome == "asked":
            assert calls == [
                ("start", words[0]),
                ("end", "asked"),
                ("start", words[2]),
                ("end", "done"),
                ("start", words[3]),
                ("end", "done"),
            ]
        elif outcome in ("done", "error"):
            assert calls == [event for text in expected for event in (("start", text), ("end", outcome))]
        assert rc == (0 if outcome == "done" else 1)
        assert stt.transcribe.await_count == len(words)
        assert all("nice weather" not in p for p in prompts)
        first_prompts = 2 if outcome == "done" else 1
        assert all("scroll down" not in p for p in prompts[:first_prompts])
        if outcome == "done":
            assert len(prompts) == 4
            assert "calendar note" in prompts[1]
            assert all("calendar note" not in p and "Task: scroll down" in p for p in prompts[2:])
            # --loop passes the previous task summaries as weak context.
            assert "Recent tasks" in prompts[2] and "open calendar" in prompts[2]
            assert "Recent tasks" in prompts[3] and "scroll down" in prompts[3]
        store = TaskStore(tmp_path / "tasks.sqlite")
        try:
            assert [t.title for t in store.list()] == expected
            if outcome == "done":
                assert len(store.list("done")) == 3
                rows = store.db.execute("SELECT task_id FROM history WHERE kind='task_done' ORDER BY id").fetchall()
                assert rows == [(1,), (2,), (3,)]
            elif outcome == "asked":
                assert len(store.list("done")) == 2
            elif outcome == "error":
                # The repeated "scroll down" supersedes the earlier failed attempt.
                assert [t.title for t in store.list("done")] == ["scroll down"]
            else:
                assert len(store.list("done")) == 0
        finally:
            store.close()

    asyncio.run(asyncio.wait_for(run(), 3))


def test_takeover_follows_the_active_request(monkeypatch, tmp_path):
    from freefall.act import backend, focus, interrupt
    from freefall.audio import session

    monitors = []
    requests = []
    front_app = object()

    def fake_start(monitor):
        monitors.append(monitor)
        return monitor

    async def queue(args, cfg, decider, switch, run_request, out, **kwargs):
        assert await run_request("first")
        assert await run_request("second")
        return 0

    async def run(brain, text, **kwargs):
        register = kwargs.get("under_lock")
        if register is not None:
            register()
        requests.append(brain)
        assert brain.front_app is front_app
        assert brain.cfg.max_turns == cfg.turns_for("drive")
        if text == "second":
            monitors[0].handle("mouse_down", None, tagged=False)
            await asyncio.sleep(0)
            assert brain.interrupted.is_set()
            assert brain.executor.user_event_count() == brain.takeovers == 1
            assert requests[0].takeovers == 0
        return SimpleNamespace(status="done", summary="ok", timings=[])

    monkeypatch.setattr(displays, "pick_display", lambda _: DisplayGeometry(1, 0, 0, 640, 480, 1, True))
    monkeypatch.setattr(backends, "make_backend", lambda *_: SimpleNamespace(name="fixture"))
    monkeypatch.setattr(Capturer, "start", lambda c: c)
    monkeypatch.setattr(backend, "make_input_backend", lambda live: backend.DryRunBackend())
    monkeypatch.setattr(focus, "make_front_app", lambda: front_app)
    monkeypatch.setattr(interrupt.UserInputMonitor, "start", fake_start)
    monkeypatch.setattr(interrupt.UserInputMonitor, "stop", lambda _: None)
    monkeypatch.setattr(session, "run_loop", queue)
    monkeypatch.setattr(Brain, "run", run)
    args = cli.build_parser().parse_args(["run", "--voice", "--loop", "--live"])
    cfg = Config(provider="fake:demo", decider="local", data_dir=str(tmp_path), runs_dir=str(tmp_path))
    assert asyncio.run(cli._run_async(args, cfg)) == 0
    assert len(monitors) == 1 and len(requests) == 2


def test_loop_wires_the_global_f1_monitor_to_run_loop(monkeypatch, tmp_path):
    from freefall.act import backend, interrupt
    from freefall.audio import session

    monitors = []
    latch = None

    def fake_start(monitor):
        monitors.append(monitor)
        return monitor

    async def run_loop(args, cfg, decider, switch, run_request, out, **kwargs):
        nonlocal latch
        latch = kwargs["f1_hotkey"]
        assert isinstance(latch, session.F1Latch)
        assert monitors and monitors[0].on_f1 is not None
        assert latch.take() is False
        monitors[0].handle("key_down", interrupt.F1_KEYCODE, tagged=False)
        assert latch.take() is True
        assert latch.take() is False
        return 0

    monkeypatch.setattr(displays, "pick_display", lambda _: DisplayGeometry(1, 0, 0, 640, 480, 1, True))
    monkeypatch.setattr(backends, "make_backend", lambda *_: SimpleNamespace(name="fixture"))
    monkeypatch.setattr(Capturer, "start", lambda c: c)
    monkeypatch.setattr(backend, "make_input_backend", lambda live: backend.DryRunBackend())
    monkeypatch.setattr(interrupt.UserInputMonitor, "start", fake_start)
    monkeypatch.setattr(interrupt.UserInputMonitor, "stop", lambda _: None)
    monkeypatch.setattr(session, "run_loop", run_loop)
    args = cli.build_parser().parse_args(["run", "--loop", "--voice-file", "fixture.wav"])
    cfg = Config(provider="fake:demo", decider="local", data_dir=str(tmp_path), runs_dir=str(tmp_path))
    assert asyncio.run(cli._run_async(args, cfg)) == 0
    assert isinstance(latch, session.F1Latch)
