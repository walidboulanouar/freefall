"""One voice loop: listen, queue requests, run them in order.

`freefall run --voice --loop` keeps the microphone, VAD, speech-to-text and
addressed-to-us check alive while the planner works. Requests are queued and
run one at a time. Spoken commands control the loop: "退出" ends the session,
"暂停" pauses voice input until F1, and "停止执行" cancels the current task and
clears the queue.
"""

from __future__ import annotations

import asyncio
import inspect
import os
import sys
import threading
from collections.abc import Awaitable, Callable
from contextlib import aclosing
from sys import platform

import httpx

from ..config import Config, _is_loopback, split_spec
from ..decide import Decider
from ..safety import KillSwitch
from .desktop import desktop_unlocked
from .local_speech import LocalTranscription
from .stt import STT, FakeSTT, missing_key
from .utterance import is_stop
from .voice import stt_failure_reason

MAX_PENDING = 8
IDLE_SECONDS = 600  # no accepted request for this long ends the loop
_DECISION_FAILURE = "voice decision failed. Freefall could not tell if you were addressing it. Check --decider."

_EXIT_COMMANDS = frozenset({"退出", "退出任务", "退出程序", "退出会话", "结束会话", "exit", "quit"})
_PAUSE_COMMANDS = frozenset({"暂停", "暂停语音", "暂停输入", "暂停语音输入", "暂停一下", "pause", "pauselistening"})
_STOP_COMMANDS = frozenset(
    {
        "停止执行",
        "停止执行任务",
        "停止运行",
        "停止当前任务",
        "停止",
        "停下",
        "停",
        "取消",
        "别动",
        "别动了",
        "stop",
        "stopexecution",
        "stopit",
        "stopnow",
        "stoplilstening",
        "cancel",
        "abort",
    }
)


def loop_source_error(args, cfg: Config) -> str | None:
    """Check before the live prompt and capture, and for direct session callers."""
    if args.voice_file is not None:
        if args.live:
            return "--voice-file --loop is dry-run only. Remove --live or use --voice."
        if not str(args.voice_file).strip():
            return "--voice-file needs a WAV file path"
    elif platform.startswith("linux"):
        return "Looping microphone input is not supported on Linux yet."
    if split_spec(cfg.stt)[0] == "off":
        return "Looped speech-to-text is off. Choose a speech model with --stt before starting voice input."
    return None


def _cloud_notice(stt: STT) -> str:
    # Vendors can be pointed at a local server, or a compatible server elsewhere.
    if isinstance(stt, (FakeSTT, LocalTranscription)):
        return ""
    try:
        if _is_loopback(httpx.URL(getattr(stt, "base_url", None) or "").host):
            return ""
    except httpx.InvalidURL:
        pass
    return " Every utterance is sent to cloud speech-to-text before the address check."


def _command_key(text: str) -> str:
    key = "".join(ch.casefold() for ch in text if ch.isalnum())
    for prefix in ("heyfreefall", "okfreefall", "freefall"):
        if key.startswith(prefix):
            key = key[len(prefix) :]
            break
    for prefix in ("请", "麻烦", "那个"):
        if key.startswith(prefix) and len(key) > len(prefix):
            key = key[len(prefix) :]
            break
    return key


def spoken_command(text: str) -> str:
    """Return "exit", "pause" or "stop" for a control utterance, else ""."""
    key = _command_key(text)
    if key in _EXIT_COMMANDS:
        return "exit"
    if key in _PAUSE_COMMANDS:
        return "pause"
    if key in _STOP_COMMANDS:
        return "stop"
    if is_stop(text):
        return "stop"
    return ""


class F1Latch:
    """Thread-safe F1 press latch written by the global input monitor."""

    def __init__(self) -> None:
        self._pressed = threading.Event()

    def press(self) -> None:
        self._pressed.set()

    def take(self) -> bool:
        if not self._pressed.is_set():
            return False
        self._pressed.clear()
        return True

    def clear(self) -> None:
        self._pressed.clear()


def f1_pressed() -> bool:
    """True when F1 is waiting in the terminal input (resumes a paused loop)."""
    try:
        if sys.platform == "win32":
            import msvcrt

            while msvcrt.kbhit():
                ch = msvcrt.getwch()
                if ch in ("\x00", "\xe0"):
                    if msvcrt.kbhit() and msvcrt.getwch() == ";":
                        return True
            return False
        if not (sys.stdin and sys.stdin.isatty()):
            return False
        import select
        import termios
        import tty

        fd = sys.stdin.fileno()
        old = termios.tcgetattr(fd)
        try:
            tty.setcbreak(fd)
            ready, _, _ = select.select([fd], [], [], 0)
            if not ready:
                return False
            data = os.read(fd, 8)
        finally:
            termios.tcsetattr(fd, termios.TCSADRAIN, old)
        return b"\x1bOP" in data or b"\x1b[11~" in data
    except Exception:
        return False


async def run_loop(
    args,
    cfg: Config,
    decider: Decider,
    switch: KillSwitch,
    run_request: Callable[[str], Awaitable[bool]],
    out: Callable[[str], None],
    *,
    release_input: Callable[[], object] | None = None,
    pause_capture: Callable[[], object] | None = None,
    resume_capture: Callable[[], Awaitable[object] | object] | None = None,
    f1_hotkey: F1Latch | None = None,
) -> int:
    from . import VoicePipeline, make_stt, mic_chunks, wav_chunks

    if error := loop_source_error(args, cfg):
        out(error)
        return 2

    loop = asyncio.get_running_loop()
    pending: asyncio.Queue[str | None] = asyncio.Queue(maxsize=MAX_PENDING)
    last_request = loop.time()
    stop_code = 1
    stats = {"succeeded": 0, "failed": 0}
    manual_paused = False
    locked = False
    exit_requested = False
    unlocked = asyncio.Event()
    unlocked.set()
    current_task: asyncio.Task[bool] | None = None
    cancel_reason: str | None = None
    clear_generation = 0

    if not args.voice_file and not desktop_unlocked():
        switch.trigger("desktop locked or unavailable")
        out(f"voice stopped: {switch.reason}")
        return 1

    def ready() -> bool:
        return not switch.stopped

    def input_paused() -> bool:
        return manual_paused or locked

    def f1_waiting() -> bool:
        return f1_hotkey.take() if f1_hotkey is not None else f1_pressed()

    def pause_capture_idle() -> None:
        if pause_capture is not None:
            pause_capture()

    async def resume_capture_for_task() -> None:
        if resume_capture is not None:
            result = resume_capture()
            if inspect.isawaitable(result):
                await result

    def clear_pending() -> int:
        nonlocal clear_generation
        clear_generation += 1
        cleared = 0
        keep_eof = False
        while True:
            try:
                item = pending.get_nowait()
            except asyncio.QueueEmpty:
                break
            if item is None:
                keep_eof = True
            else:
                cleared += 1
        if keep_eof:
            pending.put_nowait(None)
        return cleared

    def cancel_current(reason: str) -> None:
        nonlocal cancel_reason
        task = current_task
        if task is None or task.done() or cancel_reason is not None:
            return
        cancel_reason = reason
        if task.cancel():
            stats["failed"] += 1
        else:
            cancel_reason = None

    def stop_execution() -> None:
        cleared = clear_pending()
        cancel_current("stop")
        out(f"stopped execution; cleared {cleared} queued request(s)")

    def request_exit() -> None:
        nonlocal exit_requested
        exit_requested = True
        cleared = clear_pending()
        cancel_current("exit")
        out(f"voice exit requested; discarded {cleared} queued request(s)")
        switch.trigger("spoken exit")

    try:
        stt = make_stt(cfg.stt, cfg)
    except Exception as exc:
        out(f"voice input unavailable: {exc}")
        return 2
    if missing_key(stt):
        out(
            f"No key for speech to text {stt.name}, so nothing was recorded. Pick another --stt or run freefall doctor."
        )
        return 2

    class SessionSTT:
        name = stt.name

        async def transcribe(self, pcm: bytes, rate: int) -> str:
            nonlocal stop_code
            if not ready() or input_paused():
                return ""
            try:
                text = (await stt.transcribe(pcm, rate)).strip()
            except Exception as exc:
                stop_code = 3
                switch.trigger(f"speech-to-text failed ({stt_failure_reason(exc)})")
                return ""
            command = spoken_command(text)
            if command == "exit":
                request_exit()
                return ""
            if command == "pause":
                pause_voice()
                return ""
            if command == "stop":
                stop_execution()
                return ""
            return text if ready() and not input_paused() else ""

    def enqueue(text: str) -> None:
        nonlocal last_request
        if not ready() or input_paused():
            return
        if pending.full():
            out("voice queue full, newest request ignored")
            return
        pending.put_nowait(text)
        last_request = loop.time()
        out(f"voice request queued ({pending.qsize()} waiting)")

    # Only a completed request may pass the address check. An actionable
    # partial could otherwise cause an unrelated final to skip that check.
    pipe = VoicePipeline(SessionSTT(), decider, partial_every_s=float("inf"), on_final=enqueue)

    def reset_speech() -> None:
        pipe.reset()
        if pipe.events:
            pipe.events.clear()

    def pause_voice() -> None:
        nonlocal manual_paused, last_request
        if manual_paused:
            return
        manual_paused = True
        last_request = loop.time()
        if f1_hotkey is not None:
            f1_hotkey.clear()
        reset_speech()
        if args.voice_file:
            out("voice input paused. Press F1 to resume.")
        else:
            out("voice input paused; microphone off. Press F1 to resume.")

    def resume_voice() -> None:
        nonlocal manual_paused, last_request
        if not manual_paused:
            return
        manual_paused = False
        last_request = loop.time()
        if f1_hotkey is not None:
            f1_hotkey.clear()
        out("voice input resumed.")

    if getattr(args, "require_wake_word", False):
        if not hasattr(pipe, "require_wake_word"):
            out("Voice input cannot start because the wake word filter is unavailable.")
            return 2
        pipe.require_wake_word = True
        out('Start each request with "Freefall". The check happens after transcription.')
    source_name = "WAV file" if args.voice_file else "microphone"
    out(
        f"LISTENING continuously ({source_name} -> {stt.name}).{_cloud_notice(stt)} "
        'Say "退出" (exit) to end, "暂停" (pause) to mute the microphone (F1 resumes), '
        '"停止执行" (stop execution) to stop the task and clear the queue, or press Ctrl+C.'
    )
    source = wav_chunks(args.voice_file, realtime=True) if args.voice_file else mic_chunks(paused=input_paused)

    async def chunks():
        warned = False
        async for pcm, rate in source:
            if switch.stopped:
                return
            if input_paused():
                # Drop any utterance that was open before pause/lock so it
                # cannot resume or finish after input comes back.
                reset_speech()
                await asyncio.sleep(0)
                continue
            yield pcm, rate
            if switch.stopped:
                return
            if pipe.events:
                # A microphone has no clean EOF. Report a failed decision once and keep listening.
                if not args.voice_file and pipe.had_final_decision_failure and not warned:
                    out(_DECISION_FAILURE)
                    warned = True
                elif pipe.events[-1].kind == "ignored":
                    out("voice ignored")
                pipe.events.clear()  # Do not retain a session-long transcript.
                await asyncio.sleep(0)  # Give the worker a turn even with buffered audio.
        if not args.voice_file:
            raise RuntimeError("microphone stream ended")

    async def listen() -> None:
        nonlocal stop_code
        try:
            async with aclosing(source):
                await pipe.run(chunks())
            await pending.put(None)  # Only a clean file ending drains waiting work.
        except asyncio.CancelledError:
            if not switch.stopped:
                stop_code = 2
                switch.trigger("voice input cancelled")
            raise
        except Exception as exc:
            stop_code = 2
            switch.trigger(f"voice input failed: {exc}")

    def poll_lock() -> None:
        nonlocal locked, last_request
        if args.voice_file:
            return
        unlocked_now = desktop_unlocked()
        if not unlocked_now and not locked:
            locked = True
            unlocked.clear()
            last_request = loop.time()
            if f1_hotkey is not None:
                f1_hotkey.clear()
            reset_speech()
            pause_capture_idle()
            out("desktop locked: voice loop paused; unlock to resume")
            cancel_current("locked")
        elif unlocked_now and locked:
            locked = False
            unlocked.set()
            last_request = loop.time()
            if f1_hotkey is not None:
                f1_hotkey.clear()
            out("desktop unlocked: voice loop resumed")

    async def execute() -> int:
        nonlocal current_task, cancel_reason
        while True:
            if switch.stopped:
                return 1
            if manual_paused and not locked and f1_waiting():
                resume_voice()
            if locked:
                pause_capture_idle()
                await unlocked.wait()
                if switch.stopped:
                    return 1
            if pending.empty():
                # Waiting for the next utterance: stop grabbing the screen until one arrives.
                pause_capture_idle()
            epoch = clear_generation
            text = await pending.get()
            if text is None:
                break
            while True:
                if switch.stopped:
                    return 1
                if locked:
                    pause_capture_idle()
                    await unlocked.wait()
                    continue
                await resume_capture_for_task()
                if not locked and not switch.stopped:
                    break
            if switch.stopped:
                return 1
            if clear_generation != epoch:
                out("voice request discarded: queue cleared")
                continue

            async def invoke(request_text: str = text) -> bool:
                return await run_request(request_text)

            task: asyncio.Task[bool] = asyncio.create_task(invoke())
            current_task = task
            try:
                ok = await task
            except asyncio.CancelledError:
                outer = asyncio.current_task()
                if outer is not None and outer.cancelling():
                    raise
                reason = cancel_reason or "stop"
                cancel_reason = None
                out(f"voice task interrupted: {reason}")
                continue
            except Exception as exc:
                if cancel_reason is not None:
                    # Cancellation was already counted. Cleanup raised another
                    # error; clear the reason so later stops still work.
                    reason = cancel_reason
                    cancel_reason = None
                    out(f"voice task interrupted: {reason}")
                    if release_input is not None:
                        release_input()
                    if switch.stopped:
                        return 1
                    continue
                # One failed task must not end a long-running voice session.
                stats["failed"] += 1
                out(f"voice task failed: {type(exc).__name__}: {exc}")
                if release_input is not None:
                    release_input()
                if switch.stopped:
                    return 1
                continue
            finally:
                if current_task is task:
                    current_task = None
            if cancel_reason is not None:
                # The request swallowed cancellation and returned normally.
                reason = cancel_reason
                cancel_reason = None
                out(f"voice task interrupted: {reason}")
                if switch.stopped:
                    return 1
                continue
            if ok:
                stats["succeeded"] += 1
            else:
                stats["failed"] += 1
            if switch.stopped:
                return 1
        if stats["succeeded"] == 0 and stats["failed"] == 0:
            if pipe.had_final_decision_failure:
                out(_DECISION_FAILURE)
                return 3
            out("no utterance addressed to the agent; nothing to do")
            return 1
        return 0 if stats["failed"] == 0 else 1

    listener = asyncio.create_task(listen())
    worker = asyncio.create_task(execute())
    try:
        while True:
            poll_lock()
            if manual_paused and not locked and f1_waiting():
                resume_voice()
            if manual_paused or locked:
                last_request = loop.time()  # paused time does not count as idle
            if switch.stopped:
                out(f"voice stopped: {switch.reason}")
                return 0 if exit_requested else stop_code
            if not input_paused() and loop.time() - last_request >= IDLE_SECONDS:
                switch.trigger("voice session idle")
            if worker.done():
                if worker.cancelled():
                    out("voice task cancelled")
                    return 1
                return 0 if exit_requested else worker.result()
            await asyncio.wait({worker}, timeout=0.05)
    except TimeoutError:
        out("voice task exceeded its time limit")
        return 1
    finally:
        # A provider may finish successfully while handling cancellation.
        # Latch stop before it can pick up any more work.
        if not listener.done() or not worker.done():
            switch.trigger("voice session closed")
        if not worker.done() and release_input is not None:
            release_input()
        task = current_task
        if task is not None and not task.done():
            if cancel_reason is None:
                cancel_reason = "session closed"
                stats["failed"] += 1
            task.cancel()
        listener.cancel()
        worker.cancel()
        await asyncio.gather(listener, worker, return_exceptions=True)
        if task is not None and not task.done():
            await asyncio.gather(task, return_exceptions=True)
        out("voice listening off")
        out(f"session summary: {stats['succeeded']} succeeded, {stats['failed']} failed")
