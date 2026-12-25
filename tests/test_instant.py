"""Instant commands: matched before any model call, run through the safety
gate and the session's mode. No TCP, no model, no key, no real input."""

import asyncio
import json
import socket
import statistics
import sys
import time
from contextlib import asynccontextmanager
from io import BytesIO

import pytest
from PIL import Image

from freefall import instant
from freefall.commands import Command, Rejected, parse_line
from freefall.config import Config
from freefall.safety.gate import SafetyGate
from freefall.server import Hub
from freefall.server.session import HEADER
from brain_host import as_brain_host
from ws_test_server import APP_OWNER_TOKEN, owner_fields, socket_dir, ws_connection


# ------------------------------------------------------------------ grammar
@pytest.mark.parametrize(
    "text, kind, extra",
    [
        ("scroll down", "scroll", dict(dy=360)),
        ("Scroll up 5", "scroll", dict(dy=-600)),
        ("scroll down by 2 notches", "scroll", dict(dy=240)),
        ("scroll down a bit", "scroll", dict(dy=120)),
        ("scroll up a lot", "scroll", dict(dy=-960)),
        ("please scroll down.", "scroll", dict(dy=360)),
        ("Scroll down a full page", "scroll", dict(pages=1.0, dy=0)),
        ("scroll down a page", "scroll", dict(pages=1.0)),
        ("scroll up one whole screen", "scroll", dict(pages=-1.0)),
        ("scroll down 2 pages", "scroll", dict(pages=2.0)),
        ("scroll down three pages", "scroll", dict(pages=3.0)),
        ("scroll up half a page", "scroll", dict(pages=-0.5)),
        ("page down", "scroll", dict(pages=1.0)),
        ("Page up.", "scroll", dict(pages=-1.0)),
        ("Another page, please", "scroll", dict(pages=1.0)),
        ("one more page", "scroll", dict(pages=1.0)),
        ("next tab", "press", dict(keys=("control", "tab"))),
        ("go to the previous tab", "press", dict(keys=("control", "shift", "tab"))),
        ("zoom in", "press", dict(keys=("cmd", "="))),
        ("zoom out", "press", dict(keys=("cmd", "-"))),
        ("press cmd+t", "press", dict(keys=("cmd", "t"))),
        # Any whitespace after the verb, not just a literal space (#422):
        # pasted text with a tab or nonbreaking space is still this command.
        ("press\tcmd+t", "press", dict(keys=("cmd", "t"))),
        ("press\u00a0cmd+t", "press", dict(keys=("cmd", "t"))),
        ("press command shift t", "press", dict(keys=("cmd", "shift", "t"))),
        ("press return", "press", dict(keys=("return",))),
        ("click", "click", dict(count=1, button="left")),
        ("double click", "click", dict(count=2)),
        ("double\tclick", "click", dict(count=2)),
        ("right-click here", "click", dict(button="right")),
        ("right\u00a0click", "click", dict(button="right")),
        # A run of whitespace between the modifier and "click" is still that
        # click (#422): pasted text often carries tabs, double spaces or
        # nonbreaking spaces, and none of them may downgrade the action.
        ("double  click", "click", dict(count=2)),
        ("right  click", "click", dict(button="right")),
        ("double\u00a0\u00a0click", "click", dict(count=2)),
        ("right \t click", "click", dict(button="right")),
        ("double \u00a0 click", "click", dict(count=2)),
        ("right\u2003click", "click", dict(button="right")),
        ("type hello world", "type", dict(text="hello world")),
        ('type "see you at 5, ok"', "type", dict(text="see you at 5, ok")),
        ("type\thello", "type", dict(text="hello")),
        ("type\u00a0hello", "type", dict(text="hello")),
        ("open Safari", "open", dict(text="Safari")),
        ("open\tSafari", "open", dict(text="Safari")),
        ("open\u00a0Safari", "open", dict(text="Safari")),
        ("open the Downloads folder", "open", dict(text="Downloads")),
        ("open System Settings", "open", dict(text="System Settings")),
        ("open ~/Projects", "open", dict(text="~/Projects")),
    ],
)
def test_grammar_matches(text, kind, extra):
    m = instant.match(text, platform="macos")  # cmd zoom; ctrl off macOS (test_platform.py)
    assert m is not None and m.kind == kind
    for k, v in extra.items():
        assert getattr(m, k) == v


@pytest.mark.parametrize(
    "text",
    [
        "find the cheapest flight to Lisbon",
        "open settings and turn on dark mode",
        "open the file in Preview",
        "type a reply to Anna",
        "type thanks, see you then",
        "press the blue button",
        "scroll down and click buy",
        "scroll down 500",
        "click the Send button",
        "again",  # no scroll yet
        "a little more",
        "",
        "   ",
        "type",
        "open",
    ],
)
def test_everything_else_goes_to_the_model(text):
    assert instant.match(text) is None


@pytest.mark.parametrize("gap", [" \t\u00a0", " " * 600], ids=["mixed", "padded"])
def test_strip_only_the_separators_of_trailing_words(gap):
    assert instant.match(f"open my Rain  Notes{gap}APP,{gap}Please.!") == instant.Intent("open", text="Rain  Notes")
    assert instant.match(f"open the Downloads{gap}folder{gap}application") == instant.Intent("open", text="Downloads")
    assert instant.match(f"press the ctrl+t{gap}keys{gap}please") == instant.Intent("press", keys=("control", "t"))
    assert instant.match(f'type "hello  there"{gap}please') == instant.Intent("type", text="hello  there")
    assert instant.match(f"scroll down,,{gap}please!") is None


def test_padded_requests_match_or_fall_through_promptly():
    # Pasted columns can contain long runs of spaces. As in the safety
    # timing test, take the best of three to tolerate a busy runner.
    gap = " " * 1900
    elapsed = []
    for _ in range(3):
        start = time.perf_counter()
        assert instant.match(f'type "A{gap}B"') == instant.Intent("type", text=f"A{gap}B")
        assert instant.match(f"press ctrl{gap}t") == instant.Intent("press", keys=("control", "t"))
        assert instant.match(f"open Downloads{gap}folder") == instant.Intent("open", text="Downloads")
        assert instant.match(f"open Notes{gap}and type hello") is None
        assert instant.match(f"scroll down,{gap}please continue") is None
        elapsed.append(time.perf_counter() - start)
    assert min(elapsed) < 0.05, elapsed


def test_again_and_a_little_more_only_within_15_s_of_a_scroll():
    last = (100.0, 0, 360)
    again = instant.match("again", last_scroll=last, now=114.9)
    assert again.kind == "repeat" and again.scale == 1.0
    more = instant.match("a little more", last_scroll=last, now=101)
    assert more.kind == "repeat" and more.scale == 0.5
    assert instant.plan(more, 200, 100) == ["scroll 100 50 0 180"]
    assert instant.plan(again, 200, 100) == ["scroll 100 50 0 360"]
    assert instant.match("again", last_scroll=last, now=115.1) is None
    assert instant.match("keep going", last_scroll=(0, 0, -120), now=3).dy == -120
    # Half of a one-line scroll is still one line, same direction.
    assert instant.plan(instant.match("a bit more", last_scroll=(0, 0, -40), now=1), 10, 10) == ["scroll 5 5 0 -40"]


def test_a_page_is_most_of_the_frame_height_and_another_page_repeats_it():
    """Demo parity: "Scroll down a full page" then "Another page, please" run
    with no model call, so they fit a 3 to 4 second budget."""
    page = instant.match("Scroll down a full page")
    assert instant.plan(page, 1280, 800) == ["scroll 640 400 0 680"]  # 85% of 800
    assert instant.plan(instant.match("scroll up 2 pages"), 1280, 800) == ["scroll 640 400 0 -1360"]
    assert instant.plan(instant.match("scroll down half a page"), 1280, 800, (10, 20)) == ["scroll 10 20 0 340"]
    # Within 15 s of a scroll, "another page" repeats that scroll, direction included.
    up = instant.match("Another page, please", last_scroll=(100.0, 0, -680), now=105.0)
    assert up.kind == "repeat" and instant.plan(up, 1280, 800) == ["scroll 640 400 0 -680"]
    # Later than that, or with no scroll before, it is one page down.
    late = instant.match("another page", last_scroll=(100.0, 0, -680), now=130.0)
    assert late.kind == "scroll" and late.pages == 1.0
    assert instant.match("another one", last_scroll=(100.0, 0, 680), now=101.0).kind == "repeat"
    # Not page scrolls: these still go to the model.
    for text in (
        "another",
        "another one",
        "scroll down 40 pages",
        "scroll down a page and click the link",
        "go to the next page of results",
        "another tab",
    ):
        assert instant.match(text) is None, text


def test_plan_lines_parse_and_pass_through_the_gate():
    lines = []
    for text in ["scroll down", "next tab", "zoom in", "press cmd+t", "type hi", "open Safari"]:
        lines += instant.plan(instant.match(text, platform="macos"), 640, 400)
    assert lines == [
        "scroll 320 200 0 360",
        "press control+tab",
        "press cmd+=",
        "press cmd+t",
        'type "hi"',
        'open "Safari"',
    ]
    for line in lines:
        assert isinstance(parse_line(line, width=640, height=400), Command)
    # The click needs the pointer; outside the frame it is refused.
    click = instant.match("click")
    assert instant.plan(click, 640, 400, (10, 20)) == ["click 10 20"]
    assert instant.plan(instant.match("right click"), 640, 400, (10, 20)) == ["click 10 20 right"]
    assert instant.plan(instant.match("double click"), 640, 400, (10, 20)) == ["double 10 20"]
    with pytest.raises(instant.InstantError):
        instant.plan(click, 640, 400, None)
    with pytest.raises(instant.InstantError):
        instant.plan(click, 640, 400, (700, 20))
    # Scrolls land at the pointer when it is over the frame.
    assert instant.plan(instant.match("scroll up"), 640, 400, (5, 6)) == ["scroll 5 6 0 -360"]


@pytest.mark.parametrize("platform", ["macos", "windows"])
def test_open_is_a_gated_command(monkeypatch, platform):
    # The client's own platform, with its brain on the same machine.
    as_brain_host(monkeypatch, platform)
    gate = SafetyGate(platform=platform)
    cmd = parse_line('open "Safari"')
    assert isinstance(cmd, Command) and cmd.verb == "open" and cmd.args["text"] == "Safari"
    assert isinstance(parse_line('open ""'), Rejected)
    assert gate.needs_risk_check(cmd)
    # Scrolls and the tab and zoom combos are navigation: no risk call.
    for text in ["scroll down", "next tab", "previous tab", "zoom in", "zoom out"]:
        line = instant.plan(instant.match(text, platform=platform), 640, 400)[0]
        assert not gate.needs_risk_check(parse_line(line, width=640, height=400)), line
    # Dangerous text typed instantly is still denied by the gate's rules.
    typed = instant.plan(instant.match('type "sudo rm -rf /"', platform=platform), 10, 10)[0]
    assert asyncio.run(gate.check(parse_line(typed))).action == "deny"


def test_pointer_maps_through_region_or_display():
    class F:
        width, height = 128, 96
        meta = {"display": 7}

    displays = {7: {"id": 7, "width_pt": 64, "height_pt": 48, "scale": 2, "origin": [100, 50]}}
    assert instant.pointer_in_frame(110, 60, F, displays) == (20, 20)
    assert instant.pointer_in_frame(99, 60, F, displays) is None
    assert instant.pointer_in_frame(110, 60, F, {}) is None
    F.meta = {"display": 7, "region": [0, 0, 256, 192]}
    assert instant.pointer_in_frame(128, 96, F, displays) == (64, 48)
    assert instant.pointer_in_frame(float("nan"), 1, F, displays) is None


# ------------------------------------------------------------- session wire
def frame(seq=17, color="white", ts=0.5):
    buf = BytesIO()
    Image.new("RGB", (128, 96), color).save(buf, "JPEG")
    return HEADER.pack(1, ts, seq) + buf.getvalue()


async def send(ws, kind, **data):
    await ws.send(json.dumps(dict(type=kind, data=data)))


async def until(ws, kind, **fields):
    async with asyncio.timeout(3):
        while True:
            event = json.loads(await ws.recv())
            data = event["data"]
            if event["type"] == kind and fields.items() <= data.items():
                return data


class NoNetwork:
    """Fails and counts any attempt to reach the network (unix sockets pass).

    On Windows only, a connection to a socket this process listens on passes
    too: it never leaves the process, asyncio builds its self-pipe that way
    there, and the test server listens on loopback TCP (ws_test_server).
    The Windows proactor connects with ConnectEx, not socket.connect, so there
    an asyncio connection to an IP literal is not seen by this guard."""

    def __init__(self, monkeypatch):
        self.calls = []
        real_connect = socket.socket.connect
        real_connect_ex = socket.socket.connect_ex
        real_listen = socket.socket.listen
        listening = set()
        me = self

        def listen(sock, *args):
            result = real_listen(sock, *args)
            if sock.family in (socket.AF_INET, socket.AF_INET6):
                listening.add(sock.getsockname()[:2])
            return result

        def leaves_process(sock, address):
            return sock.family in (socket.AF_INET, socket.AF_INET6) and tuple(address[:2]) not in listening

        def connect(sock, address):
            if leaves_process(sock, address):
                me.calls.append(("connect", address))
                raise AssertionError(f"network call to {address}")
            return real_connect(sock, address)

        def connect_ex(sock, address):
            if leaves_process(sock, address):
                me.calls.append(("connect_ex", address))
                raise AssertionError(f"network call to {address}")
            return real_connect_ex(sock, address)

        def getaddrinfo(*args, **kwargs):
            me.calls.append(("getaddrinfo", args[:2]))
            raise AssertionError("DNS lookup")

        def no_model(*args, **kwargs):
            me.calls.append(("model", args[:1]))
            raise AssertionError("a model was built")

        if sys.platform == "win32":
            monkeypatch.setattr(socket.socket, "listen", listen)
        monkeypatch.setattr(socket.socket, "connect", connect)
        monkeypatch.setattr(socket.socket, "connect_ex", connect_ex)
        monkeypatch.setattr(socket, "getaddrinfo", getaddrinfo)
        monkeypatch.setattr("freefall.server.session.get_provider", no_model)


@asynccontextmanager
async def client(mode="dry-run", **cfg):
    # A real provider and decider spec with no key set: instant commands must
    # not need either.
    config = Config(**{"provider": "openai:gpt-6-luna", "decider": "openai:gpt-6-luna", "stt": "fake:search", **cfg})
    hub = Hub(config, owner_token=APP_OWNER_TOKEN)  # the app that started the brain
    with socket_dir() as tmp:
        async with ws_connection(hub.websocket, tmp + "/ws") as ws:
            await send(
                ws,
                "session.create",
                mode=mode,
                modes=["dry-run", "background", "drive"],
                drive_consent=True,
                **owner_fields(),
                displays=[dict(id=7, width_pt=64, height_pt=48, scale=2, origin=[100, 50])],
            )
            await until(ws, "computer.label.updated", label="Listening")
            await ws.send(frame())
            await send(ws, "media.frame.meta", seq=17, display=7)
            s = next(iter(hub.sessions))
            await s.ring.wait_first()
            yield ws, s


async def page_moved(ws, s, color):
    """The client's next frame after an action: `color` differs from the last
    frame's when the screen moved, and is the same picture when it did not."""
    await asyncio.sleep(0.05)
    seq = s.ring.seq + 1
    await ws.send(frame(seq, color=color, ts=1.0 + seq))
    await send(ws, "media.frame.meta", seq=seq, display=7)


async def ack(ws, c, ok=True, error=None):
    r = dict(cmd_id=c["cmd_id"], at=1, ok=ok)
    if error:
        r["error"] = error
    await send(ws, "computer.command.results", results=[r])


@pytest.mark.parametrize("platform", ["win32", "darwin"])
def test_no_network_passes_only_this_process_listeners_and_only_on_windows(monkeypatch, platform):
    monkeypatch.setattr(sys, "platform", platform)
    net = NoNetwork(monkeypatch)
    with socket.socket() as server:
        server.bind(("127.0.0.1", 0))
        server.listen()
        own = server.getsockname()
        blocked = [("127.0.0.1", 9), ("127.0.0.2", own[1])]  # a local model server; same port, other host
        if platform == "win32":
            with socket.socket() as inside:
                inside.connect(own)
        else:
            blocked.insert(0, own)  # macOS and Linux stay as strict as before
        for address in blocked:
            with socket.socket() as outside, pytest.raises(AssertionError, match="network call"):
                outside.connect(address)
    assert net.calls == [("connect", a) for a in blocked]


def test_done_check_scroll_down_text_to_posted_event_under_50_ms_no_network(monkeypatch):
    """Done check: typed "scroll down" -> `computer.commands` posted to the
    client and acknowledged, under 50 ms, with zero network calls."""
    for name in ("OPENAI_API_KEY", "OPENROUTER_API_KEY", "ANTHROPIC_API_KEY", "GEMINI_API_KEY"):
        monkeypatch.delenv(name, raising=False)
    net = NoNetwork(monkeypatch)
    to_command, to_ack = [], []

    async def run():
        async with client("dry-run") as (ws, s):
            for _ in range(7):
                t0 = time.perf_counter()
                await send(ws, "input.text.append", text="scroll down")
                c = (await until(ws, "computer.commands"))["cmds"][0]
                to_command.append((time.perf_counter() - t0) * 1000)
                assert c["line"] == "scroll 64 48 0 360" and c["mode"] == "dry-run"
                await ack(ws, c)
                report = await until(ws, "clock.report", cmd_id=c["cmd_id"])
                to_ack.append((time.perf_counter() - t0) * 1000)
                assert report["inf"] is not None
                await until(ws, "computer.label.updated", label="Listening")
                await asyncio.wait_for(s.job, 1)

    asyncio.run(run())
    print(
        f"\ninstant scroll: text->posted median {statistics.median(to_command):.1f} ms "
        f"(max {max(to_command):.1f}), text->acknowledged median {statistics.median(to_ack):.1f} ms "
        f"(max {max(to_ack):.1f}), network calls {len(net.calls)}"
    )
    assert net.calls == []
    assert statistics.median(to_command) < 50
    assert statistics.median(to_ack) < 50


def test_instant_runs_through_gate_and_mode(monkeypatch):
    NoNetwork(monkeypatch)

    async def run():
        async with client("background") as (ws, s):
            await send(ws, "input.text.append", text="next tab")
            safety = await until(ws, "computer.safety.finished")
            assert safety["outcome"] == "allow"  # control+tab is a safe navigation combo
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == "press control+tab" and c["mode"] == "background"
            await ack(ws, c)
            done = await until(ws, "task.updated", state="done")
            assert done["title"] == "next tab"
            await asyncio.wait_for(s.job, 1)

            # The gate's rules apply: dangerous text is denied, nothing is sent.
            await send(ws, "input.text.append", text='type "sudo rm -rf ~"')
            assert (await until(ws, "computer.safety.finished"))["outcome"] == "block"
            err = await until(ws, "error", code="instant")
            assert "did not run" in err["message"]
            await asyncio.wait_for(s.job, 1)
            assert not any(v == "type" for _, v, _ in s.acted)

    asyncio.run(run())


@pytest.mark.parametrize("mode", ["background", "drive"])
def test_scroll_down_is_done_only_when_the_screen_moves(monkeypatch, mode):
    """Public benchmark: "scroll down" was reported done while the page stayed
    still. The client accepting the scroll is not enough: the next frames must
    show a change, else the task stops and says nothing moved."""
    NoNetwork(monkeypatch)

    async def scroll(ws, s, then_frame):
        await send(ws, "input.text.append", text="scroll down")
        c = (await until(ws, "computer.commands"))["cmds"][0]
        assert c["line"] == "scroll 64 48 0 360"
        await ack(ws, c)
        if then_frame is not None:
            await page_moved(ws, s, then_frame)

    async def run():
        async with client(mode) as (ws, s):
            s.cfg.app_response_timeout_s = 0.3
            # The page moved: a changed frame after the scroll.
            await scroll(ws, s, "gray")
            await until(ws, "task.updated", title="scroll down", state="done")
            await asyncio.wait_for(s.job, 2)
            # The page stayed still: the next frame is the same picture.
            await scroll(ws, s, "gray")
            err = await until(ws, "error", code="instant")
            assert "nothing on screen moved" in err["message"]
            await asyncio.wait_for(s.job, 2)
            assert s.stopped
            # No new frame at all: it cannot say it scrolled either.
            s.stopped.clear()
            await scroll(ws, s, None)
            err = await until(ws, "error", code="instant")
            assert "no new screen frame" in err["message"]
            await asyncio.wait_for(s.job, 2)
            assert s.stopped

    asyncio.run(run())


def test_dry_run_scroll_does_not_wait_for_the_screen(monkeypatch):
    NoNetwork(monkeypatch)

    async def run():
        async with client("dry-run") as (ws, s):
            await send(ws, "input.text.append", text="scroll down")
            await ack(ws, (await until(ws, "computer.commands"))["cmds"][0])
            await until(ws, "task.updated", title="scroll down", state="done")
            await asyncio.wait_for(s.job, 1)
            assert not s.stopped

    asyncio.run(run())


def test_again_repeats_the_last_scroll_and_click_uses_the_pointer(monkeypatch):
    NoNetwork(monkeypatch)

    async def run():
        async with client("drive") as (ws, s):
            await send(ws, "input.text.append", text="scroll down 2", pointer=dict(x=110, y=60))
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == "scroll 20 20 0 240" and c["mode"] == "drive"
            await ack(ws, c)
            await page_moved(ws, s, "gray")
            await asyncio.wait_for(s.job, 1)
            # No pointer with this request (typed): the frame centre.
            await send(ws, "input.text.append", text="a little more")
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == "scroll 64 48 0 120"
            await ack(ws, c)
            await page_moved(ws, s, "silver")
            await asyncio.wait_for(s.job, 1)
            assert not s.stopped
            # A typed "click" has no pointer: nothing is clicked.
            await send(ws, "input.text.append", text="click")
            assert "pointer" in (await until(ws, "error", code="instant"))["message"]
            await asyncio.wait_for(s.job, 1)
            await send(ws, "input.text.append", text="click", pointer=dict(x=110, y=60))
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == "click 20 20" and c["target"] == dict(x=20, y=20, display=7)
            await ack(ws, c)
            await asyncio.wait_for(s.job, 1)
            # Outside the frame: no click, a plain-words error.
            await send(ws, "input.text.append", text="click", pointer=dict(x=10, y=10))
            assert "pointer" in (await until(ws, "error", code="instant"))["message"]
            await asyncio.wait_for(s.job, 1)
            # A client refusal ends the instant task with its reason.
            await send(ws, "input.text.append", text="open Nonexistent App")
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == 'open "Nonexistent"'
            await ack(ws, c, ok=False, error="open_not_found")
            assert "no app or folder" in (await until(ws, "error", code="instant"))["message"]

    asyncio.run(run())


def test_spoken_click_lands_at_the_pointer_from_push_to_talk(monkeypatch):
    """Voice: synthesized PCM and a fake recognizer, never the microphone."""
    NoNetwork(monkeypatch)

    async def run():
        async with client("dry-run", stt="fake:click") as (ws, s):
            await ws.send(HEADER.pack(2, 0, 1) + b"\x00\x10\x00\xf0" * 1200)  # a square wave, not silence
            await send(ws, "input.audio.end", pointer=dict(x=132, y=74))
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == "click 64 48" and c["mode"] == "dry-run"
            await ack(ws, c)
            await until(ws, "task.updated", title="click", state="done")

    asyncio.run(run())


def test_unmatched_text_still_goes_to_the_model(monkeypatch):
    built = []

    class Planner:
        name = "fake:test"
        timing = None

        async def stream(self, *a, **kw):
            yield 'done "ok"\n'

    def provider(*args, **kwargs):
        built.append(args[0])
        return Planner()

    monkeypatch.setattr("freefall.server.session.get_provider", provider)
    monkeypatch.setenv(
        "OPENAI_API_KEY", "test-key"
    )  # stand-in planner: no real key, but a task's start checks that one is set (missing_key)

    async def run():
        async with client("dry-run", decider="fake") as (ws, s):
            await send(ws, "input.text.append", text="find the cheapest flight")
            await until(ws, "computer.label.updated", label="Thinking")
            await ack(ws, (await until(ws, "computer.commands"))["cmds"][0])  # the model's done line
            await asyncio.wait_for(s.job, 3)
            # "again" with no scroll in the last 15 s is not instant either.
            await send(ws, "input.text.append", text="again")
            await until(ws, "computer.label.updated", label="Thinking")
            await ack(ws, (await until(ws, "computer.commands"))["cmds"][0])
            await asyncio.wait_for(s.job, 3)

    asyncio.run(run())
    assert built == ["openai:gpt-6-luna", "openai:gpt-6-luna"]


@pytest.mark.parametrize(
    "request_text, expected_line, refusal, expected_err",
    [
        ("open Nonexistent App", 'open "Nonexistent"', "open_not_found", "no app or folder"),
        ("open example.com", 'open "https://example.com"', "open_not_found", "no app or folder"),
        # Public #923 with the lead's rule: an app name with a spoken full
        # stop stays an app, and a host keeps its https link.
        ("Open Notes.", 'open "Notes"', "open_not_found", "no app or folder"),
        ("Open Amazon.com.", 'open "https://Amazon.com"', "open_not_found", "no app or folder"),
        ("open YouTube", 'open "YouTube"', "off_target_app", "only acts in its target app"),
    ],
)
def test_open_refusals_stay_instant_and_never_call_planner(
    monkeypatch, request_text, expected_line, refusal, expected_err
):
    as_brain_host(monkeypatch, "macos")
    net = NoNetwork(monkeypatch)
    monkeypatch.setenv("OPENAI_API_KEY", "test-key")

    async def run():
        async with client("background", decider="fake") as (ws, s):
            await send(ws, "input.text.append", text=request_text)
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == expected_line
            await ack(ws, c, ok=False, error=refusal)
            err = await until(ws, "error", code="instant")
            assert expected_err in err["message"]
            await until(ws, "computer.label.updated", label="Listening")
            await asyncio.wait_for(s.job, 3)
            assert s.stopped

    asyncio.run(run())
    assert net.calls == []


@pytest.mark.parametrize("prefix", ["Write that", "Right that", "Please write that,", "Could you type that"])
@pytest.mark.parametrize(
    "body",
    [
        "I have a dentist appointment tomorrow.",
        "I have a dentist appointment tomorrow at 10 AM.",
        "Meet Zoë O’Neil on May 3 at 9:05.",
    ],
)
def test_voice_dictation_is_literal(prefix, body):
    intent = instant.dictation(f"{prefix} {body}")
    assert intent == instant.Intent("type", text=body)
    assert len(instant.plan(intent, 800, 600)) == 1


def test_voice_prefix_is_narrow():
    assert instant.dictation("Turn right at the intersection") is None
    assert instant.dictation("Write a letter to Emma") is None
    assert instant.dictation("Write that") is None


@pytest.mark.parametrize("phrase", ["Open Fidelity", "Open Fidelity folder.", "Open the folder Fidelity"])
def test_folder_follow_up(phrase):
    assert instant.match(phrase) == instant.Intent("open", text="Fidelity")


@pytest.mark.parametrize(
    ("phrase", "flag"),
    [
        ("Right that I have a dentist appointment tomorrow.", "dictation"),
        ("Write that I have a dentist appointment tomorrow at 10 AM.", "dictation"),
        ("Open my Offers folder.", "instant_open"),
        ("Open Fidelity.", "instant_open"),
    ],
)
def test_spoken_mac_request_marks_active_task_before_action(monkeypatch, phrase, flag):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client() as (ws, session):
            session.platform = "macos"
            await send(ws, "input.text.append", text=phrase, spoken=True)
            active = await until(ws, "task.updated", state="active")
            assert active.get(flag) and active["origin"] == "user" and active["title"] == phrase

    asyncio.run(run())


def test_reminder_title_time_is_literal():
    assert (
        instant.dictation("Type Dentist Appointment Tomorrow at 10am.").text == "Dentist Appointment Tomorrow at 10am."
    )
    assert instant.dictation("Type a reply to Sam at 10am.") is None


@pytest.mark.parametrize("reply", ["retry.", "Retry in the Reminders app."])
def test_retry_reuses_only_failed_dictation(monkeypatch, reply):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client() as (ws, session):
            original = session.tasks.add("Write that I have a dentist appointment tomorrow.")
            session.tasks.done(original.id)
            session.stopped.add(original.id)
            session.dictation_id = original.id
            await session.listen(b"", transcript=reply, retry_dictation="stale")
            assert "expired" in (await until(ws, "error"))["message"]
            if "Reminders" in reply:
                await session.listen(b"", transcript=reply, retry_dictation=str(original.id))
                assert "Reminders" in (await until(ws, "error"))["message"]
            await session.listen(b"", transcript=reply, retry_dictation=str(original.id), reminders_front=True)
            active = await until(ws, "task.updated", state="active")
            assert active["dictation"] and active["title"] == original.title

    asyncio.run(run())


@pytest.mark.parametrize("pending", [True, False])
def test_new_reminder_waits_for_title_and_types_once(monkeypatch, pending):
    as_brain_host(monkeypatch, "macos")
    net = NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="fake") as (ws, session):
            body = "I have a dentist appointment tomorrow."
            phrase = "Write a new reminder saying that " + body
            retry = None
            if pending:
                original = session.tasks.add("Right that " + body)
                session.tasks.done(original.id)
                session.stopped.add(original.id)
                session.dictation_id = original.id
                phrase = "New reminder."
                retry = str(original.id)
            await session.listen(b"", transcript=phrase, reminders_front=True, retry_dictation=retry)
            assert (await until(ws, "task.updated", state="active"))["new_reminder"]
            first = (await until(ws, "computer.commands"))["cmds"][0]
            assert first["line"] == "press cmd+n"
            await ack(ws, first)
            await asyncio.sleep(1.4)
            await send(
                ws,
                "client.state",
                held=[],
                frontmost_bundle="com.apple.reminders",
                ax_focus={"role": "AXTextField", "title": "", "after_cmd": first["cmd_id"]},
            )
            second = (await until(ws, "computer.commands"))["cmds"][0]
            assert second["line"] == f'type "{body}"'
            await ack(ws, second)
            await until(ws, "task.updated", state="done")
            await asyncio.wait_for(session.job, 3)

    asyncio.run(run())
    assert net.calls == []


def test_new_reminder_does_not_match_incidental_mentions():
    assert instant.reminder("Make a new reminder.").text == ""
    assert instant.reminder("Tell me about a new reminder.") is None
    assert instant.reminder("Delete the new reminder.") is None


def test_reminder_declined_shortcut_never_types(monkeypatch):
    as_brain_host(monkeypatch, "macos")
    net = NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="fake") as (ws, session):
            await session.listen(b"", transcript="Write a new reminder saying call Sam.", reminders_front=True)
            first = (await until(ws, "computer.commands"))["cmds"][0]
            await ack(ws, first, ok=False, error="reminders_not_front")
            await until(ws, "task.updated", state="stopped")
            assert session.serial == 1

    asyncio.run(run())
    assert net.calls == []


def test_reply_colors_scope_and_reset():
    assert instant.reply_colors("Make your text yellow on a black background.") == {
        "text": "yellow",
        "background": "black",
    }
    assert instant.reply_colors("Change the overlay background color to grey") == {"background": "gray"}
    assert instant.reply_colors("Change the color of your text to blue") == {"text": "blue"}
    assert instant.reply_colors("Restore your default colors") == {"reset": "yes"}
    for text in ("Make the text blue", "Change your text to green in Notes", "Type make your text blue"):
        assert instant.reply_colors(text) is None


def test_user_colors_and_navigation_context(monkeypatch):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="fake") as (ws, s):
            for spoken in (True, False):
                await send(ws, "input.text.append", text="Make your text blue", spoken=spoken)
                done = await until(ws, "task.updated", state="done")
                assert done["reply_colors"] == {"text": "blue"}
            assert not s.history
            s.memory = "enabled"
            await send(ws, "input.text.append", text="Open Google Chrome")
            await ack(ws, (await until(ws, "computer.commands"))["cmds"][0])
            await until(ws, "task.updated", state="done")
            await asyncio.wait_for(s.job, 2)
            assert s.history == [("Open Google Chrome", "Completed open using the desktop client.", True)]
            s.memory = ""
            assert not s.history

    asyncio.run(run())


def test_live_text_stays_with_active_backend_and_filters_reply(monkeypatch):
    from types import SimpleNamespace
    from unittest.mock import AsyncMock

    NoNetwork(monkeypatch)
    secret = "freefall-synthetic-secret"
    monkeypatch.setenv("OPENAI_API_KEY", secret)

    async def run():
        async with client() as (ws, s):
            backend = SimpleNamespace(send_text=AsyncMock())
            s.live = SimpleNamespace(backend=backend)
            try:
                await send(ws, "input.text.append", text="Continue", live=True)
                for _ in range(100):
                    if backend.send_text.await_count:
                        break
                    await asyncio.sleep(0.01)
                backend.send_text.assert_awaited_once_with("Continue")
                await s.emit("live.transcript", role="agent", text=secret)
                assert secret not in (await until(ws, "live.transcript"))["text"]
            finally:
                s.live = None
            await send(ws, "input.text.append", text="Continue", live=True)
            assert "Live ended" in (await until(ws, "error"))["message"]

    asyncio.run(run())


@pytest.mark.parametrize(
    "target,request_text,matched",
    [
        ("current", "Open a new tab.", True),
        ("explicit", "Open a new tab in Google Chrome.", True),
        ("explicit", "Open a new tab", False),
        ("current", "Open a new tab in Safari", False),
        ("current", "Open a new tab and search for cats", False),
        (None, "New tab", False),
    ],
)
def test_chrome_target_scope(target, request_text, matched):
    assert instant.chrome_tab(request_text, target) is matched


def test_chrome_background_tab_uses_one_gated_press(monkeypatch):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client("background", stt="fake:Open a new tab.", decider="fake") as (ws, session):
            session.platform = "macos"
            await send(ws, "client.state", frontmost_app="Finder", held=[])
            await ws.send(HEADER.pack(2, 0, 1) + b"\x00\x10\x00\xf0" * 24000)
            await send(ws, "input.audio.end", chrome_target="current", measure_voice=True)
            active = await until(ws, "task.updated", state="active")
            assert active["chrome_tab"] and active["origin"] == "user"
            assert (await until(ws, "computer.safety.finished"))["outcome"] == "allow"
            cmds = (await until(ws, "computer.commands"))["cmds"]
            assert [c["line"] for c in cmds] == ["press cmd+t"]
            await ack(ws, cmds[0])
            await until(ws, "task.updated", state="done")
            await asyncio.wait_for(session.job, 1)
            assert session.serial == 1

    asyncio.run(run())


@pytest.mark.parametrize("fail_at", ["open", "new", None])
def test_open_reminders_compound_request(monkeypatch, fail_at):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="local") as (ws, session):
            body = "I have a dentist appointment on June 5th at 10 a.m."
            await session.listen(b"", transcript="Open reminders and write that " + body)
            assert (await until(ws, "task.updated", state="active"))["new_reminder"]
            for stage, line in (("open", 'open "Reminders"'), ("new", "press cmd+n")):
                (command,) = (await until(ws, "computer.commands"))["cmds"]
                assert command["line"] == line
                if stage == fail_at:
                    await ack(ws, command, ok=False, error="reminders_not_front")
                    await asyncio.wait_for(session.job, 2)
                    assert session.serial == (1 if stage == "open" else 2)
                    return
                await ack(ws, command)
            await asyncio.sleep(1.4)
            await send(
                ws,
                "client.state",
                held=[],
                frontmost_bundle="com.apple.reminders",
                ax_focus={"role": "AXTextField", "title": "", "after_cmd": command["cmd_id"]},
            )
            (title,) = (await until(ws, "computer.commands"))["cmds"]
            assert title["line"] == f'type "{body}"'
            await ack(ws, title)
            await until(ws, "task.updated", state="done")
            await asyncio.wait_for(session.job, 2)
            assert session.serial == 3

    asyncio.run(run())


def test_open_reminder_scope():
    assert (
        instant.open_reminder("Open Reminder and right that Call Maya on June 5 at 10 AM").text
        == "Call Maya on June 5 at 10 AM"
    )
    assert instant.open_reminder("Open Reminders and write that Call Maya and then send a message") is None
    assert instant.open_reminder("Open Reminders") is None


@pytest.mark.parametrize(
    ("phrase", "body"),
    [
        ("Type goddit", "got it"),
        ("Write that I goddit.", "I got it."),
        ("Type got it", "got it"),
        ("Type turn right at the next light.", "turn right at the next light."),
        ("Right that turn right at the next light.", "turn right at the next light."),
        ("Write that Goddit called Zoë on June 5 at 10 AM.", "Goddit called Zoë on June 5 at 10 AM."),
        ('Type "Goddit".', "Goddit"),
        ("Type XYZ into the current field", "XYZ"),
    ],
)
def test_dictated_payload_context(phrase, body):
    assert instant.dictation(phrase).text == body


def test_acknowledgement_alone_is_not_dictation():
    assert instant.dictation("Got it.") is None
    assert instant.dictation("Turn right at the next light.") is None
    assert instant.match("Type goddit").text == "goddit"


@pytest.mark.parametrize(
    ("app", "bundle"),
    [("Reminders", "com.apple.reminders"), ("Notes", "com.apple.Notes"), ("TextEdit", "com.apple.TextEdit")],
)
def test_draft_in_named_app(monkeypatch, app, bundle):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="local") as (ws, session):
            await session.listen(b"", transcript=f"Open {app} and type XYZ.")
            active = await until(ws, "task.updated", state="active")
            assert active.get("new_reminder") if app == "Reminders" else active["new_editor"] == app
            for line in (f'open "{app}"', "press cmd+n"):
                (cmd,) = (await until(ws, "computer.commands"))["cmds"]
                assert cmd["line"] == line
                await ack(ws, cmd)
            await asyncio.sleep(1.4)
            await send(
                ws,
                "client.state",
                held=[],
                frontmost_bundle=bundle,
                ax_focus={"role": "AXTextArea", "title": "", "after_cmd": cmd["cmd_id"]},
            )
            (write,) = (await until(ws, "computer.commands"))["cmds"]
            assert write["line"] == 'type "XYZ"'
            await ack(ws, write)
            await until(ws, "task.updated", state="done")
            assert session.serial == 3

    asyncio.run(run())


def test_voice_draft_choice_waits_for_reply(monkeypatch):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="local") as (ws, session):
            await session.listen(b"", transcript="Open Notes or Reminders and type XYZ")
            ask = await until(ws, "task.updated", state="done")
            assert ask["needs_input"] and ask["dictation"] and session.serial == 0
            await session.listen(b"", transcript="Notes.", retry_dictation=str(ask["task_id"]))
            assert (await until(ws, "task.updated", state="active"))["new_editor"] == "Notes"
            (cmd,) = (await until(ws, "computer.commands"))["cmds"]
            assert cmd["line"] == 'open "Notes"'
            await ack(ws, cmd, ok=False, error="cancelled")
            await asyncio.wait_for(session.job, 2)
            assert session.serial == 1

    asyncio.run(run())


@pytest.mark.parametrize(
    ("phrase", "answer", "expected"),
    [
        ("Type GANET.", "First", "got it"),
        ("Type GANNIT", "got it", "got it"),
        ('Type "Ganit"', "second", "Ganit"),
    ],
)
def test_uncertain_name_is_not_silently_changed(monkeypatch, phrase, answer, expected):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client() as (ws, s):
            await s.listen(b"", transcript=phrase)
            question = await until(ws, "task.updated", state="done")
            assert question["needs_input"] and s.serial == 0
            await s.listen(b"", transcript=answer, retry_dictation=str(question["task_id"]))
            (write,) = (await until(ws, "computer.commands"))["cmds"]
            assert write["line"] == f'type "{expected}"'
            await ack(ws, write)
            await until(ws, "task.updated", state="done")
            assert s.serial == 1

    asyncio.run(run())


def test_cold_launch_hold_waits_for_recovery_before_one_new_item(monkeypatch):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)

    async def run():
        async with client("background", decider="local") as (ws, session):
            await session.listen(b"", transcript="Open Reminders and type XYZ")
            (opening,) = (await until(ws, "computer.commands"))["cmds"]
            session.note_frames_held("focus not yet known")
            await ack(ws, opening)
            await asyncio.sleep(0.15)
            assert session.serial == 1 and not session.job.done()
            session.note_frames_held(None)
            await ws.send(frame(18, ts=1.0))
            (create,) = (await until(ws, "computer.commands"))["cmds"]
            assert create["line"] == "press cmd+n"
            await ack(ws, create, ok=False, error="unverified")
            await asyncio.wait_for(session.job, 2)
            assert session.serial == 2

    asyncio.run(run())


@pytest.mark.parametrize(
    "request_text, expected_line, says",
    [
        # A public review: "open YouTube" meant the website and got only "no app or folder".
        (
            "open YouTube",
            'open "YouTube"',
            ["no app or folder is named “YouTube”", "“open example.com”", "so the model plans it"],
        ),
        ("open the browser", 'open "browser"', ["is named “browser”"]),
        # A long name still ends with the whole hint (the error is cut at 300 characters).
        ("open " + "A" * 60, 'open "' + "A" * 60 + '"', ["so the model plans it"]),
        # A link or a folder path that did not open keeps the plain message.
        ("open example.com", 'open "https://example.com"', ["no app or folder by that name"]),
        ("open ~/Projects", 'open "~/Projects"', ["no app or folder by that name"]),
    ],
)
def test_open_not_found_says_what_to_say_instead_and_still_calls_no_planner(
    monkeypatch, request_text, expected_line, says
):
    as_brain_host(monkeypatch, "macos")
    net = NoNetwork(monkeypatch)
    monkeypatch.setenv("OPENAI_API_KEY", "test-key")

    async def run():
        async with client("background", decider="fake") as (ws, s):
            await send(ws, "input.text.append", text=request_text)
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == expected_line
            await ack(ws, c, ok=False, error="open_not_found")
            message = (await until(ws, "error", code="instant"))["message"]
            assert message.startswith(f"“{request_text}” did not run: ")
            for words in says:
                assert words in message, message
            await asyncio.wait_for(s.job, 3)

    asyncio.run(run())
    assert net.calls == []
