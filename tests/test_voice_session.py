"""The --loop voice session: queue, spoken commands, lock pause and summary."""

import asyncio
import os
import sys
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock

import pytest

from freefall import audio, cli
from freefall.audio import local_speech, session
from freefall.config import Config
from freefall.decide.base import Answer
from freefall.decide.local import LocalDecider
from freefall.safety import KillSwitch

SPEECH = b"\x40\x1f" * 1600
SILENCE = bytes(16000)


async def eventually(predicate, timeout=1.0):
    end = asyncio.get_running_loop().time() + timeout
    while not predicate():
        if asyncio.get_running_loop().time() >= end:
            raise AssertionError("condition not met in time")
        await asyncio.sleep(0.001)


def start(
    monkeypatch,
    chunks,
    words,
    run,
    switch,
    log,
    *,
    file=False,
    release=None,
    pause_capture=None,
    resume_capture=None,
    f1_hotkey=None,
):
    # Exercise a supported microphone with a simulated lock state on every CI host.
    monkeypatch.setattr(session, "platform", "darwin")
    stt = SimpleNamespace(name="fixture", transcribe=AsyncMock(side_effect=words))
    monkeypatch.setattr(audio, "make_stt", lambda *_: stt)
    if file:
        monkeypatch.setattr(audio, "wav_chunks", chunks)
    else:

        def mic_factory(*args, **kwargs):
            return chunks()

        monkeypatch.setattr(audio, "mic_chunks", mic_factory)
    args = SimpleNamespace(voice_file="test.wav" if file else None, live=False)
    return session.run_loop(
        args,
        SimpleNamespace(stt="fake"),
        LocalDecider(),
        switch,
        run,
        log.append,
        release_input=release,
        pause_capture=pause_capture,
        resume_capture=resume_capture,
        f1_hotkey=f1_hotkey,
    )


@pytest.mark.parametrize(
    "text,expected",
    [
        ("退出", "exit"),
        ("Freefall，退出！", "exit"),
        ("退出任务", "exit"),
        ("请退出。", "exit"),
        ("暂停", "pause"),
        ("暂停语音输入", "pause"),
        ("Freefall, pause!", "pause"),
        ("pause", "pause"),
        ("Pause.", "pause"),
        ("exit", "exit"),
        ("Exit!", "exit"),
        ("停止执行", "stop"),
        ("停止", "stop"),
        ("stop", "stop"),
        ("stop execution", "stop"),
        ("Stop execution!", "stop"),
        ("别动了。", "stop"),
        ("取消", "stop"),
        ("退出任务管理器", ""),
        ("暂停播放音乐", ""),
        ("open notes", ""),
        ("stop the music", ""),
    ],
)
def test_spoken_commands(text, expected):
    assert session.spoken_command(text) == expected


@pytest.mark.parametrize(
    "keys,expected",
    [
        (["\x00", ";"], True),
        (["\xe0", ";"], True),
        (["\x00", "<"], False),
        (["a"], False),
    ],
)
def test_f1_pressed_reads_windows_console(monkeypatch, keys, expected):
    fake = SimpleNamespace(kbhit=lambda: bool(keys), getwch=lambda: keys.pop(0) if keys else "")
    monkeypatch.setattr(session.sys, "platform", "win32")
    monkeypatch.setitem(sys.modules, "msvcrt", fake)
    assert session.f1_pressed() is expected


@pytest.mark.parametrize("payload,expected", [(b"\x1bOP", True), (b"\x1b[11~", True), (b"\x1b[A", False)])
def test_f1_pressed_reads_posix_terminal(monkeypatch, payload, expected):
    read_fd, write_fd = os.pipe()
    try:
        os.write(write_fd, payload)
        termios = SimpleNamespace(tcgetattr=lambda fd: [0], tcsetattr=lambda fd, when, old: None, TCSADRAIN=0)
        tty = SimpleNamespace(setcbreak=lambda fd: None)
        select = SimpleNamespace(select=lambda r, w, x, timeout: (r, [], []))
        monkeypatch.setattr(session.sys, "platform", "linux")
        monkeypatch.setitem(sys.modules, "termios", termios)
        monkeypatch.setitem(sys.modules, "tty", tty)
        monkeypatch.setitem(sys.modules, "select", select)
        monkeypatch.setattr(session.sys, "stdin", SimpleNamespace(isatty=lambda: True, fileno=lambda: read_fd))
        assert session.f1_pressed() is expected
    finally:
        os.close(read_fd)
        os.close(write_fd)


@pytest.mark.parametrize("available", [False, True])
def test_required_wake_word_checked_before_input(monkeypatch, available):
    args = SimpleNamespace(voice_file="test.wav", live=False, require_wake_word=True)
    pipe = SimpleNamespace(had_final_decision_failure=False, run=AsyncMock())
    if available:
        pipe.require_wake_word = False
    monkeypatch.setattr(audio, "VoicePipeline", lambda *a, **kw: pipe)
    monkeypatch.setattr(audio, "make_stt", lambda *_: SimpleNamespace(name="fixture"))

    async def chunks():
        yield SILENCE, 16000

    def open_source(*args, **kwargs):
        assert available and pipe.require_wake_word
        return chunks()

    monkeypatch.setattr(audio, "wav_chunks", open_source)
    log = []
    result = asyncio.run(session.run_loop(args, Config(), LocalDecider(), KillSwitch(), AsyncMock(), log.append))
    if available:
        pipe.run.assert_awaited_once()
        assert result == 1  # no addressed utterance
    else:
        pipe.run.assert_not_awaited()
        assert result == 2 and any("wake word filter is unavailable" in line for line in log)


@pytest.mark.parametrize("ending", ["escape", "idle", "disconnect", "stt", "source cancelled"])
def test_session_endings_abort_the_active_task_and_full_queue(monkeypatch, ending):
    async def scenario():
        running, full = asyncio.Event(), asyncio.Event()
        audio_closed, task_closed, released = asyncio.Event(), asyncio.Event(), asyncio.Event()
        switch, log, started = KillSwitch(), [], []
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        words = ["open notes"] + ["scroll down"] * session.MAX_PENDING
        if ending == "stt":
            words.append(RuntimeError("private STT details"))

        async def run(text):
            started.append(text)
            running.set()
            try:
                await asyncio.Future()
            except asyncio.CancelledError:
                # A provider that suppresses cancellation still counts as interrupted.
                assert released.is_set() and switch.stopped
                return True
            finally:
                task_closed.set()

        async def chunks():
            try:
                for i in range(1 + session.MAX_PENDING):
                    yield SPEECH, 16000
                    yield SILENCE, 16000
                    if i == 0:
                        await running.wait()
                full.set()
                if ending == "escape":
                    switch.on_escape(1)
                    switch.on_escape(1.2)
                elif ending == "idle":
                    monkeypatch.setattr(session, "IDLE_SECONDS", 0)
                elif ending == "disconnect":
                    raise OSError("lost input")
                elif ending == "source cancelled":
                    raise asyncio.CancelledError
                elif ending == "stt":
                    yield SPEECH, 16000
                    yield SILENCE, 16000
                await asyncio.Future()
            finally:
                audio_closed.set()

        job = asyncio.create_task(start(monkeypatch, chunks, words, run, switch, log, release=released.set))
        await full.wait()
        expected = {"disconnect": 2, "stt": 3, "source cancelled": 2}
        assert await asyncio.wait_for(job, 2) == expected.get(ending, 1)
        assert audio_closed.is_set() and task_closed.is_set() and released.is_set() and switch.stopped
        assert started == ["open notes"]
        assert f"({session.MAX_PENDING} waiting)" in " ".join(log)
        assert "private STT details" not in " ".join(log)
        assert log[-1] == "session summary: 0 succeeded, 1 failed"

    asyncio.run(asyncio.wait_for(scenario(), 2.5))


def test_spoken_stop_execution_clears_the_queue_and_keeps_listening(monkeypatch):
    async def scenario():
        running, closed = asyncio.Event(), asyncio.Event()
        switch, log, started = KillSwitch(), [], []
        pause_calls = []

        async def run(text):
            started.append(text)
            if text == "open notes":
                running.set()
                try:
                    await asyncio.Future()
                except asyncio.CancelledError:
                    closed.set()
                    return True  # swallow cancellation, as a stalled provider might
            return True

        words = ["open notes", "scroll down", "scroll up", "停止执行", "close notes", "退出"]

        async def chunks():
            try:
                yield SPEECH, 16000
                yield SILENCE, 16000
                await running.wait()
                yield SPEECH, 16000
                yield SILENCE, 16000  # scroll down
                await eventually(lambda: any("(1 waiting)" in line for line in log))
                yield SPEECH, 16000
                yield SILENCE, 16000  # scroll up
                await eventually(lambda: any("(2 waiting)" in line for line in log))
                yield SPEECH, 16000
                yield SILENCE, 16000  # 停止执行
                await eventually(lambda: any("stopped execution" in line for line in log) and closed.is_set())
                before = len(pause_calls)
                yield SPEECH, 16000
                yield SILENCE, 16000  # close notes
                await eventually(lambda: started == ["open notes", "close notes"])
                await eventually(lambda: len(pause_calls) > before)
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        job = asyncio.create_task(
            start(
                monkeypatch,
                chunks,
                words,
                run,
                switch,
                log,
                pause_capture=lambda: pause_calls.append(1),
            )
        )
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes", "close notes"]
        text = "\n".join(log)
        assert "stopped execution; cleared 2 queued request(s)" in text
        assert "voice task interrupted: stop" in text
        assert "voice exit requested" in text
        assert log[-1] == "session summary: 1 succeeded, 1 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_cancelled_task_cleanup_error_does_not_poison_later_stops(monkeypatch):
    async def scenario():
        first_running, first_closed = asyncio.Event(), asyncio.Event()
        second_running, second_closed = asyncio.Event(), asyncio.Event()
        switch, log, started = KillSwitch(), [], []

        async def run(text):
            started.append(text)
            if text == "open notes":
                first_running.set()
                try:
                    await asyncio.Future()
                except asyncio.CancelledError:
                    first_closed.set()
                    raise RuntimeError("cleanup failed") from None
            if text == "scroll down":
                second_running.set()
                try:
                    await asyncio.Future()
                finally:
                    second_closed.set()
            return True

        words = ["open notes", "停止执行", "scroll down", "stop execution", "close notes", "退出"]

        async def chunks():
            try:
                yield SPEECH, 16000
                yield SILENCE, 16000  # open notes
                await first_running.wait()
                yield SPEECH, 16000
                yield SILENCE, 16000  # 停止执行
                await eventually(lambda: first_closed.is_set() and any("interrupted: stop" in line for line in log))
                yield SPEECH, 16000
                yield SILENCE, 16000  # scroll down
                await second_running.wait()
                yield SPEECH, 16000
                yield SILENCE, 16000  # stop execution again
                await eventually(
                    lambda: second_closed.is_set() and sum("interrupted: stop" in line for line in log) >= 2
                )
                yield SPEECH, 16000
                yield SILENCE, 16000  # close notes
                await eventually(lambda: started == ["open notes", "scroll down", "close notes"])
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        job = asyncio.create_task(start(monkeypatch, chunks, words, run, switch, log))
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes", "scroll down", "close notes"]
        assert "cleanup failed" not in "\n".join(log)
        assert log[-1] == "session summary: 1 succeeded, 2 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_mic_chunks_releases_and_reopens_the_stream_while_paused(monkeypatch):
    from freefall.audio import sources

    opened, closed = [], []
    state = {"paused": False}

    class FakeStream:
        def __init__(self, **kwargs):
            self.callback = kwargs["callback"]
            self.handle = None

        def __enter__(self):
            self.id = len(opened) + 1
            opened.append(self.id)
            loop = asyncio.get_running_loop()

            def feed():
                self.callback(b"\x01\x00" * 160, 160, None, None)
                self.handle = loop.call_later(0.005, feed)

            self.handle = loop.call_later(0.005, feed)
            return self

        def __exit__(self, *exc):
            closed.append(self.id)
            if self.handle is not None:
                self.handle.cancel()

    monkeypatch.setitem(sys.modules, "sounddevice", SimpleNamespace(RawInputStream=FakeStream))

    async def scenario():
        gen = sources.mic_chunks(paused=lambda: state["paused"])
        first = await asyncio.wait_for(gen.__anext__(), 1)
        assert first == (b"\x01\x00" * 160, 16000)
        assert opened == [1] and closed == []

        state["paused"] = True
        resumed = asyncio.create_task(gen.__anext__())
        await eventually(lambda: closed == [1])
        await asyncio.sleep(0.05)
        assert not resumed.done() and opened == [1]

        state["paused"] = False
        assert await asyncio.wait_for(resumed, 1) == (b"\x01\x00" * 160, 16000)
        assert opened == [1, 2] and closed == [1]
        await gen.aclose()
        assert closed == [1, 2]

    asyncio.run(asyncio.wait_for(scenario(), 2))


def test_spoken_pause_pauses_input_until_f1(monkeypatch):
    async def scenario():
        switch, log, started = KillSwitch(), [], []
        fade = {"pressed": False}
        pause_calls = []

        async def run(text):
            started.append(text)
            return True

        words = ["暂停", "open notes", "退出"]

        async def chunks():
            try:
                yield SPEECH, 16000
                yield SILENCE, 16000  # 暂停
                await eventually(lambda: any("voice input paused" in line for line in log))
                yield SPEECH, 16000
                yield SILENCE, 16000  # ignored while paused
                await asyncio.sleep(0.05)
                assert started == []
                fade["pressed"] = True
                await eventually(lambda: any("voice input resumed" in line for line in log))
                fade["pressed"] = False
                before = len(pause_calls)
                yield SPEECH, 16000
                yield SILENCE, 16000  # open notes
                await eventually(lambda: started == ["open notes"])
                await eventually(lambda: len(pause_calls) > before)
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        monkeypatch.setattr(session, "f1_pressed", lambda: fade["pressed"])
        job = asyncio.create_task(
            start(
                monkeypatch,
                chunks,
                words,
                run,
                switch,
                log,
                pause_capture=lambda: pause_calls.append(1),
            )
        )
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes"]
        text = "\n".join(log)
        assert "voice input paused; microphone off. Press F1 to resume." in text
        assert "voice input resumed." in text
        assert log[-1] == "session summary: 1 succeeded, 0 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_global_f1_resumes_voice_while_a_task_is_running(monkeypatch):
    async def scenario():
        switch, log, started = KillSwitch(), [], []
        latch = session.F1Latch()
        running = asyncio.Event()

        async def run(text):
            started.append(text)
            running.set()
            await asyncio.Future()

        words = ["open notes", "暂停", "退出"]

        async def chunks():
            try:
                for _ in range(2):
                    yield SPEECH, 16000
                    yield SILENCE, 16000  # open notes, then 暂停
                await eventually(lambda: running.is_set() and any("voice input paused" in line for line in log))
                await asyncio.sleep(0.05)
                assert started == ["open notes"] and not any("voice input resumed" in line for line in log)
                latch.press()
                await eventually(lambda: any("voice input resumed" in line for line in log))
                assert started == ["open notes"] and not any("result #" in line for line in log)
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        job = asyncio.create_task(start(monkeypatch, chunks, words, run, switch, log, f1_hotkey=latch))
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes"]
        assert "voice input resumed." in "\n".join(log)
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_lock_pauses_the_task_and_resumes_on_unlock(monkeypatch):
    async def scenario():
        running, closed = asyncio.Event(), asyncio.Event()
        unlocked = {"value": True}
        switch, log, started = KillSwitch(), [], []
        pause_calls = []

        async def run(text):
            started.append(text)
            if text == "open notes":
                running.set()
                try:
                    await asyncio.Future()
                except asyncio.CancelledError:
                    closed.set()
                    return True
            return True

        words = ["open notes", "scroll down", "退出"]

        async def chunks():
            try:
                yield SPEECH, 16000
                yield SILENCE, 16000
                await running.wait()
                unlocked["value"] = False
                await eventually(lambda: any("desktop locked" in line for line in log) and closed.is_set())
                yield SPEECH, 16000
                yield SILENCE, 16000  # ignored while locked
                await asyncio.sleep(0.05)
                assert started == ["open notes"] and not switch.stopped
                unlocked["value"] = True
                await eventually(lambda: any("desktop unlocked" in line for line in log))
                before = len(pause_calls)
                yield SPEECH, 16000
                yield SILENCE, 16000  # scroll down
                await eventually(lambda: started == ["open notes", "scroll down"])
                await eventually(lambda: len(pause_calls) > before)
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: unlocked["value"])
        job = asyncio.create_task(
            start(
                monkeypatch,
                chunks,
                words,
                run,
                switch,
                log,
                pause_capture=lambda: pause_calls.append(1),
            )
        )
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes", "scroll down"]
        text = "\n".join(log)
        assert "desktop locked: voice loop paused; unlock to resume" in text
        assert "voice task interrupted: locked" in text
        assert "desktop unlocked: voice loop resumed" in text
        assert log[-1] == "session summary: 1 succeeded, 1 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_lock_during_capture_resume_resumes_capture_before_task(monkeypatch):
    async def scenario():
        switch, log, started = KillSwitch(), [], []
        unlocked = {"value": True}
        paused = {"value": False}
        resume_calls = []

        def pause_capture():
            paused["value"] = True

        async def resume_capture():
            resume_calls.append(1)
            paused["value"] = False
            if len(resume_calls) == 1:
                # The desktop locks while we are waiting for a fresh capture.
                unlocked["value"] = False
                await eventually(lambda: any("desktop locked" in line for line in log))

        async def run(text):
            started.append((text, paused["value"]))
            return True

        words = ["open notes", "退出"]

        async def chunks():
            try:
                yield SPEECH, 16000
                yield SILENCE, 16000  # open notes
                await eventually(lambda: len(resume_calls) == 1 and any("desktop locked" in line for line in log))
                unlocked["value"] = True
                await eventually(lambda: any("desktop unlocked" in line for line in log))
                await eventually(lambda: [text for text, _ in started] == ["open notes"])
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: unlocked["value"])
        job = asyncio.create_task(
            start(
                monkeypatch,
                chunks,
                words,
                run,
                switch,
                log,
                pause_capture=pause_capture,
                resume_capture=resume_capture,
            )
        )
        assert await asyncio.wait_for(job, 3) == 0
        assert started == [("open notes", False)]
        assert len(resume_calls) >= 2
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_lock_discards_speech_started_before_lock(monkeypatch):
    async def scenario():
        switch, log, unlocked = KillSwitch(), [], {"value": True}
        stt = SimpleNamespace(name="fixture", transcribe=AsyncMock(return_value="退出"))
        old_speech = b"\x40\x1f" * 1600
        new_speech = b"\x30\x20" * 1600

        async def chunks(*args, **kwargs):
            try:
                yield old_speech * 2, 16000
                unlocked["value"] = False
                await eventually(lambda: any("desktop locked" in line for line in log))
                yield SILENCE, 16000  # consumed while locked; resets the pipeline
                unlocked["value"] = True
                await eventually(lambda: any("desktop unlocked" in line for line in log))
                yield new_speech, 16000
                yield SILENCE, 16000
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "platform", "darwin")
        monkeypatch.setattr(session, "desktop_unlocked", lambda: unlocked["value"])
        monkeypatch.setattr(audio, "make_stt", lambda *_: stt)
        monkeypatch.setattr(audio, "mic_chunks", chunks)
        args = SimpleNamespace(voice_file=None, live=False)
        run = AsyncMock(return_value=True)
        job = asyncio.create_task(
            session.run_loop(args, SimpleNamespace(stt="fake"), LocalDecider(), switch, run, log.append)
        )
        assert await asyncio.wait_for(job, 3) == 0
        run.assert_not_awaited()
        assert stt.transcribe.await_count == 1
        pcm = stt.transcribe.await_args.args[0]
        assert old_speech[:64] not in pcm and new_speech[:64] in pcm
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_failed_task_result_keeps_listening_and_runs_the_queue(monkeypatch):
    async def scenario():
        switch, log, started = KillSwitch(), [], []

        async def run(text):
            started.append(text)
            return text != "open notes"

        words = ["open notes", "scroll down", "退出"]

        async def chunks():
            try:
                for _ in range(2):
                    yield SPEECH, 16000
                    yield SILENCE, 16000
                await eventually(lambda: started == ["open notes", "scroll down"])
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        job = asyncio.create_task(start(monkeypatch, chunks, words, run, switch, log))
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes", "scroll down"]
        assert log[-1] == "session summary: 1 succeeded, 1 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_unexpected_task_error_is_isolated(monkeypatch):
    async def scenario():
        switch, log, started, releases, pause_calls = KillSwitch(), [], [], [], []

        async def run(text):
            started.append(text)
            if text == "open notes":
                raise RuntimeError("planner exploded")
            return True

        words = ["open notes", "scroll down", "退出"]

        async def chunks():
            try:
                for i in range(2):
                    yield SPEECH, 16000
                    yield SILENCE, 16000
                    if i == 0:
                        await eventually(lambda: any("voice task failed" in line for line in log))
                await eventually(lambda: started == ["open notes", "scroll down"])
                await eventually(lambda: len(pause_calls) >= 2)
                assert not switch.stopped
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        audio_closed = asyncio.Event()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        job = asyncio.create_task(
            start(
                monkeypatch,
                chunks,
                words,
                run,
                switch,
                log,
                release=lambda: releases.append(1),
                pause_capture=lambda: pause_calls.append(1),
            )
        )
        assert await asyncio.wait_for(job, 3) == 0
        assert started == ["open notes", "scroll down"]
        text = "\n".join(log)
        assert "voice task failed: RuntimeError: planner exploded" in text
        assert releases
        assert log[-1] == "session summary: 1 succeeded, 1 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_capture_pauses_while_idle_and_resumes_before_a_task(monkeypatch):
    async def scenario():
        switch, log, events = KillSwitch(), [], []
        paused, audio_closed = asyncio.Event(), asyncio.Event()

        def pause():
            events.append("pause")
            paused.set()

        async def resume():
            events.append("resume")

        async def run(text):
            events.append(f"run:{text}")
            return True

        words = ["open notes", "退出"]

        async def chunks():
            await paused.wait()
            try:
                yield SPEECH, 16000
                yield SILENCE, 16000  # open notes
                await eventually(lambda: events.count("run:open notes") == 1)
                await eventually(lambda: events.count("pause") >= 2)
                yield SPEECH, 16000
                yield SILENCE, 16000  # 退出
                await asyncio.Future()
            finally:
                audio_closed.set()

        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
        job = asyncio.create_task(
            start(monkeypatch, chunks, words, run, switch, log, pause_capture=pause, resume_capture=resume)
        )
        assert await asyncio.wait_for(job, 3) == 0
        assert events == ["pause", "resume", "run:open notes", "pause"]
        assert log[-1] == "session summary: 1 succeeded, 0 failed"
        assert audio_closed.is_set()

    asyncio.run(asyncio.wait_for(scenario(), 3.5))


def test_late_transcript_cannot_start_work_or_reopen_a_blocked_source(monkeypatch):
    async def scenario():
        switch, log, run = KillSwitch(), [], AsyncMock()
        monkeypatch.setattr(session, "desktop_unlocked", lambda: True)

        async def late(*args):
            switch.trigger("monitor stopped")
            try:
                await asyncio.Future()
            except asyncio.CancelledError:
                return "scroll down"

        async def chunks():
            yield SPEECH, 16000
            yield SILENCE, 16000
            await asyncio.Future()

        assert await start(monkeypatch, chunks, late, run, switch, log) == 1
        run.assert_not_awaited()
        assert all("scroll down" not in line for line in log)

    asyncio.run(asyncio.wait_for(scenario(), 2))


def test_overflow_drops_only_newest_and_file_drains(monkeypatch):
    async def scenario():
        monkeypatch.setattr(session, "MAX_PENDING", 2)
        running, ready = asyncio.Event(), asyncio.Event()
        switch, log, started = KillSwitch(), [], []
        words = ["open notes", "type stop", "scroll down", "close notes"]

        async def run(text):
            started.append(text)
            running.set()
            await ready.wait()
            return True

        async def chunks(*args, **kwargs):
            for i in range(len(words)):
                yield SPEECH, 16000
                yield SILENCE, 16000
                if i == 0:
                    await running.wait()
            ready.set()

        assert await start(monkeypatch, chunks, words, run, switch, log, file=True) == 0
        assert started == words[:-1]
        assert sum("queue full" in line for line in log) == 1
        assert log[-1] == "session summary: 3 succeeded, 0 failed"

    asyncio.run(asyncio.wait_for(scenario(), 2))


def test_long_utterances_are_checked_only_once_and_eof_finishes_the_last(monkeypatch, tmp_path):
    monkeypatch.setattr(session, "platform", "linux")
    path = tmp_path / "requests.wav"
    audio.write_wav(path, (SPEECH * 20 + SILENCE * 2) * 2 + SPEECH * 20, 16000)
    words = ["open notes", "unrelated conversation", "then scroll down"]
    stt = SimpleNamespace(name="fixture", transcribe=AsyncMock(side_effect=words))
    run = AsyncMock(return_value=True)
    log = []
    playback = audio.wav_chunks
    monkeypatch.setattr(audio, "wav_chunks", lambda path, realtime: playback(path, realtime=False))
    monkeypatch.setattr(audio, "make_stt", lambda *_: stt)
    args = SimpleNamespace(voice_file=str(path), live=False)
    cfg = SimpleNamespace(stt="fake", partial_every_s=0)
    rc = asyncio.run(session.run_loop(args, cfg, LocalDecider(), KillSwitch(), run, log.append))
    assert rc == 0 and stt.transcribe.await_count == len(words)
    assert [call.args[0] for call in run.await_args_list] == [words[0], words[2]]
    assert "voice ignored" in log and words[1] not in " ".join(log)
    assert log[-1] == "session summary: 2 succeeded, 0 failed"


@pytest.mark.parametrize(
    "scores,code",
    [([None], 3), ([None, 0.0], 3), ([0.0], 1), ([None, 1.0], 0)],
)
def test_file_distinguishes_decision_failure_from_background_speech(monkeypatch, scores, code):
    async def chunks(*args, **kwargs):
        for i in range(len(scores)):
            if i:
                yield SILENCE, 16000
            yield SPEECH, 16000  # The last decision happens at EOF.

    answers = [
        RuntimeError("private detail") if p is None else [Answer("addressed_to_agent", "predicate", probability=p)]
        for p in scores
    ]
    monkeypatch.setattr(LocalDecider, "decide", AsyncMock(side_effect=answers))
    run, log = AsyncMock(return_value=True), []
    words = ["private transcript", "open notes"][: len(scores)]
    assert asyncio.run(start(monkeypatch, chunks, words, run, KillSwitch(), log, file=True)) == code
    assert [call.args[0] for call in run.await_args_list] == (["open notes"] if code == 0 else [])
    output = " ".join(log)
    assert ("voice decision failed" in output) == (code == 3)
    assert ("--decider" in output) == (code == 3)
    assert ("no utterance addressed" in output) == (code == 1)
    assert "private" not in output


def test_mic_reports_a_failed_decision_and_keeps_listening(monkeypatch):
    monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
    decisions = AsyncMock(
        side_effect=[[], TimeoutError(), [Answer("addressed_to_agent", "predicate", probability=1.0)]]
    )
    monkeypatch.setattr(LocalDecider, "decide", decisions)
    run, log = AsyncMock(return_value=False), []

    async def chunks():
        for _ in range(3):
            yield SPEECH, 16000
            yield SILENCE, 16000
        await eventually(lambda: run.await_count == 1)
        yield SPEECH, 16000
        yield SILENCE, 16000  # 退出: a failed task no longer ends the loop
        await asyncio.Future()

    job = start(monkeypatch, chunks, ["private transcript"] * 2 + ["open notes", "退出"], run, KillSwitch(), log)
    assert asyncio.run(asyncio.wait_for(job, 2)) == 0
    run.assert_awaited_once_with("open notes")
    assert sum("voice decision failed" in line and "--decider" in line for line in log) == 1
    assert "private transcript" not in " ".join(log)
    assert log[-1] == "session summary: 0 succeeded, 1 failed"


def test_locked_desktop_never_opens_the_microphone(monkeypatch):
    monkeypatch.setattr(session, "desktop_unlocked", lambda: False)
    run = AsyncMock()
    rc = asyncio.run(start(monkeypatch, lambda: pytest.fail("opened mic"), [], run, KillSwitch(), []))
    assert rc == 1
    run.assert_not_awaited()


@pytest.mark.parametrize(
    "options,platform,message",
    [
        (["--voice-file", "test.wav", "--live"], "win32", "dry-run only"),
        (["--voice-file", "test.wav", "--live", "--yes-live"], "darwin", "dry-run only"),
        (["--voice"], "linux", "not supported on Linux yet"),
        (["--voice", "--live"], "linux", "not supported on Linux yet"),
    ],
)
def test_unsupported_sources_stop_before_confirmation_capture_or_audio(monkeypatch, capsys, options, platform, message):
    monkeypatch.setattr(session, "platform", platform)
    monkeypatch.setattr(cli, "_run_async", lambda *_: pytest.fail("started capture"))
    monkeypatch.setattr("builtins.input", lambda *_: pytest.fail("prompted for live mode"))
    monkeypatch.setattr(audio, "make_stt", lambda *_: pytest.fail("created speech provider"))
    command = ["run", "--loop", *options]
    assert cli.main(command) == 2
    assert message in capsys.readouterr().err

    # A direct caller also cannot use a recording for live input.
    args = cli.build_parser().parse_args(command)
    run, log = AsyncMock(), []
    rc = asyncio.run(session.run_loop(args, Config(), LocalDecider(), KillSwitch(), run, log.append))
    assert rc == 2 and message in log[0]
    run.assert_not_awaited()


def test_loop_source_checked_before_local_model_and_capture(monkeypatch, capsys):
    monkeypatch.setattr(session, "platform", "darwin")
    monkeypatch.setattr(cli, "_run_async", lambda *_: pytest.fail("started capture"))
    problem = Mock(return_value="speech model is missing")
    monkeypatch.setattr(local_speech, "problem", problem)
    command = ["run", "--loop", "--stt", "parakeet:v3"]

    assert cli.main([*command, "--voice-file", "test.wav", "--live"]) == 2
    assert "dry-run only" in capsys.readouterr().err
    problem.assert_not_called()

    assert cli.main([*command, "--voice"]) == 2
    assert "speech model is missing" in capsys.readouterr().err
    problem.assert_called_once_with("parakeet:v3")


@pytest.mark.parametrize(
    "spec,endpoint,cloud",
    [
        ("openai:whisper-1", "https://speech.example/v1", True),
        ("groq:whisper", "https://speech.example/v1", True),
        ("gemini:flash", "https://speech.example/v1beta", True),
        ("deepseek:asr", "https://speech.example", True),
        ("openai-compatible:asr", "https://speech.example/v1", True),
        ("openai-compatible:asr", "http://localhost:8000/v1", False),
        ("openai:whisper-1", "http://[::1]:8000/v1", False),
        ("whisper-local", "http://127.0.0.1:8178/v1", False),
        ("parakeet:v3", "", False),
        ("canary:180m-flash", "", False),
        ("whisper:small", "", False),
        ("whisper:turbo", "", False),
        ("fake:test", "", False),
    ],
)
def test_listening_line_discloses_cloud_speech_before_microphone_opens(monkeypatch, spec, endpoint, cloud):
    cfg = Config(stt=spec)
    monkeypatch.setattr(Config, "api_key", lambda *_: "fixture")
    vendor = spec.split(":")[0]
    monkeypatch.setenv(f"FREEFALL_{vendor.upper().replace('-', '_')}_BASE_URL", endpoint)
    monkeypatch.setattr(session, "platform", "win32")
    monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
    args = SimpleNamespace(voice_file=None, live=False)
    switch, log, run = KillSwitch(), [], AsyncMock()

    async def chunks():
        switch.trigger("test complete")
        yield SILENCE, 16000

    def open_microphone(*args, **kwargs):
        (line,) = [line for line in log if line.startswith("LISTENING continuously")]
        assert ("every utterance is sent to cloud speech-to-text" in line.lower()) == cloud
        assert "speech.example" not in line
        return chunks()

    monkeypatch.setattr(audio, "mic_chunks", open_microphone)
    rc = asyncio.run(session.run_loop(args, cfg, LocalDecider(), switch, run, log.append))
    assert rc == 1 and switch.reason == "test complete"
    run.assert_not_awaited()


@pytest.mark.parametrize("policy", [False, True], ids=["explicit", "kept-local"])
@pytest.mark.parametrize("entry", ["cli", "session"])
def test_looped_speech_off_refuses_before_capture(monkeypatch, capsys, policy, entry):
    from freefall.safety.egress import keep_unnamed_local

    cfg = Config(provider="ollama:demo", decider="local", stt="off")
    if policy:
        cfg.stt = "openai:example"
        keep_unnamed_local(cfg, "local planner")
        assert cfg.stt == "off"
    monkeypatch.setattr(session, "platform", "win32")
    monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
    monkeypatch.setattr(audio, "mic_chunks", lambda *a, **k: pytest.fail("opened microphone"))
    command = ["run", "--voice", "--loop", "--no-tap"]
    if entry == "cli":
        monkeypatch.setattr(cli, "_config_from_args", lambda _: cfg)
        monkeypatch.setattr(cli, "_run_async", lambda *_: pytest.fail("started capture"))
        assert cli.main(command) == 2
        message = capsys.readouterr().err
    else:
        args = cli.build_parser().parse_args(command)
        run, log = AsyncMock(), []
        assert asyncio.run(session.run_loop(args, cfg, LocalDecider(), KillSwitch(), run, log.append)) == 2
        run.assert_not_awaited()
        message = "\n".join(log)
    assert "speech-to-text is off" in message and "--stt" in message
    assert "LISTENING" not in message and "cloud" not in message


def test_missing_speech_key_never_opens_looped_input(monkeypatch):
    monkeypatch.setattr(session, "platform", "win32")
    monkeypatch.setattr(session, "desktop_unlocked", lambda: True)
    monkeypatch.setattr(Config, "api_key", lambda *_: None)
    monkeypatch.setattr(audio, "mic_chunks", lambda *a, **k: pytest.fail("microphone opened"))
    args = SimpleNamespace(voice_file=None, live=False)
    log, run = [], AsyncMock()
    cfg = Config(stt="gemini:gemini-3.1-flash-lite")
    rc = asyncio.run(session.run_loop(args, cfg, LocalDecider(), KillSwitch(), run, log.append))
    assert rc == 2 and "nothing was recorded" in log[0]
    assert not any("LISTENING" in line for line in log)
    run.assert_not_awaited()


@pytest.mark.parametrize(
    "args",
    [
        [],
        ["--text", "open notes"],
        ["--voice", "--text", "open notes"],
        ["--voice", "--voice-file", "fixture.wav"],
        ["--voice", "--voice-file", ""],
        ["--voice-file", " "],
        ["--voice", "--live", "--no-tap"],
        ["--voice", "--live", "--stt", "fake:scroll down"],
        ["--voice", "--live", "--decider", "fake"],
    ],
)
def test_invalid_loop_options_never_start_capture(monkeypatch, args):
    monkeypatch.setattr(session, "platform", "win32")
    monkeypatch.setattr(cli, "_run_async", lambda *_: pytest.fail("started the CLI"))
    assert cli.main(["run", "--loop", *args]) == 2


def test_live_loop_keeps_existing_no_confirm_setting(monkeypatch):
    # Users who turn confirmations off in their config can still run --live --loop;
    # the gate still asks for always-ask actions.
    monkeypatch.setattr(session, "platform", "win32")
    cfg = Config(provider="openai:gpt-6-luna", decider="local", stt="openai:whisper-1")
    monkeypatch.setattr(cli, "_config_from_args", lambda _: cfg)
    monkeypatch.setattr(cli, "_run_async", AsyncMock(return_value=0))
    assert cli.main(["run", "--loop", "--voice", "--live", "--no-confirm", "--yes-live"]) == 0
    cli._run_async.assert_awaited_once()
