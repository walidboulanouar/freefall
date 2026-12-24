"""The frame fence, brain side (protocol: SessionCreated.fence).

A client stamps its frames with two counters: `frame_gen_id` (the screen
changed) and `focus_gen_id` (the focused window changed, or the user acted).
The brain sends both back with every line planned on that frame, and the
client refuses the line (`fence_rejected`) when the screen has moved on. The
brain then closes the reply, drops the lines left of it and plans again on a
frame from after the refusal; it backs off when that keeps happening, and stops.

No TCP, model or OS input: real WebSocket frames against a fake planner.
"""

import asyncio
import json
import time

import pytest

from freefall.config import Config, ConfigError, load_config
from freefall.providers.fake import FakeProvider
from freefall.server import dispatch
from freefall.server.dispatch import fence_rejected
from test_server import client, frame, send, until

GENS = ("frame_gen_id", "focus_gen_id")


class Planner(FakeProvider):
    """Each call streams the next reply, then waits until it is closed."""

    def __init__(self, *replies):
        super().__init__()
        self.replies = list(replies)
        self.prompts = []
        self.closed_at = []

    async def stream(self, messages, **kwargs):
        self.prompts.append("\n".join(str(m.content) for m in messages))
        reply = self.replies.pop(0) if self.replies else 'done "ok"\n'
        try:
            yield reply
            if "done" not in reply:
                await asyncio.sleep(30)
                yield "click 99 99\n"
        finally:
            self.closed_at.append(time.monotonic())


def use(monkeypatch, *replies):
    planner = Planner(*replies)
    monkeypatch.setattr("freefall.server.session.get_provider", lambda *_: planner)
    return planner


async def see(ws, seq, gens=None, color="white", delay=0.0):
    await ws.send(frame(seq, color))
    await asyncio.sleep(delay)
    await send(ws, "media.frame.meta", seq=seq, display=7, **dict(zip(GENS, gens or ())))


async def next_line(ws):
    return (await until(ws, "computer.commands"))["cmds"][0]


async def answer(ws, c, reason=None, now=None):
    if reason is None:
        result = dict(ok=True)
    else:
        fence = dict(reason=reason, **dict(zip(GENS, now)))
        result = dict(ok=False, error=f"fence_rejected: {reason}", observed={"via": "none", "fence": fence})
    await send(ws, "computer.command.results", results=[dict(cmd_id=c["cmd_id"], at=1, **result)])


async def stamped(ws, s, *gens, seq=18, **kw):
    """The client's first stamped frame, in the ring with its metadata."""
    await see(ws, seq, gens, **kw)
    async with asyncio.timeout(2):
        while not s.stamps_frames:
            await asyncio.sleep(0.001)


# ------------------------------------------------------------------ pass-through


def test_every_line_carries_the_generations_of_the_frame_it_was_planned_on(monkeypatch):
    planner = use(monkeypatch, 'click 4 6\ntype "hello"\npress a\ndone "ok"\n')

    async def run():
        async with client() as (ws, s):
            await stamped(ws, s, 1042, 3)
            await send(ws, "input.text.append", text="test")
            for i, line in enumerate(("click 4 6", 'type "hello"', "press a", 'done "ok"')):
                c = await next_line(ws)
                assert c["line"] == line and c["frame_seq"] == 18
                assert (c["frame_gen_id"], c["focus_gen_id"]) == (1042, 3)
                # A newer frame meanwhile does not make the old plan look newer.
                await see(ws, 19 + i, (1050 + i, 3))
                await answer(ws, c)
            await until(ws, "task.updated", state="done")
            assert {"frame_gen_id": 1053, "focus_gen_id": 3}.items() <= s.ring.newest().meta.items()

    asyncio.run(run())
    assert planner.prompts and not any("gen_id" in p or "1042" in p for p in planner.prompts)


def test_the_client_hears_the_mode_and_older_clients_get_plain_lines(monkeypatch):
    use(monkeypatch, "press a\n")

    async def run():
        async with client() as (ws, s):
            assert s.cfg.fence == "on" and not s.stamps_frames
            await send(ws, "input.text.append", text="test")
            c = await next_line(ws)  # its frame carried no generations
            assert not set(GENS) & c.keys()
            await answer(ws, c)

    asyncio.run(run())


@pytest.mark.parametrize("mode", ["on", "strict", "off"])
def test_session_created_names_the_mode(mode):
    from test_protocol_spec import FakeWS
    from freefall.server.session import Session

    async def run():
        ws = FakeWS()
        s = Session(Config(provider="fake", decider="fake", stt="fake:search", fence=mode), ws)
        await s.create(dict(mode="dry-run", modes=["dry-run"]))
        await s.close()
        return next(e for e in ws.text if e["type"] == "session.created")["data"]

    assert asyncio.run(run())["fence"] == mode


def test_off_sends_no_generations(monkeypatch):
    use(monkeypatch, "press a\n")

    async def run():
        async with client() as (ws, s):
            s.cfg.fence = "off"
            await stamped(ws, s, 5, 1)
            await send(ws, "input.text.append", text="test")
            assert not set(GENS) & (await next_line(ws)).keys()

    asyncio.run(run())


def test_metadata_still_on_its_way_is_waited_for(monkeypatch):
    # The JPEG comes before its media.frame.meta: a line planned in that gap
    # would go out without generations, and the client would refuse it.
    use(monkeypatch, "press a\n")

    async def run():
        async with client() as (ws, s):
            await stamped(ws, s, 5, 1)
            await ws.send(frame(19, "black"))
            async with asyncio.timeout(2):
                while s.ring.newest().seq != 19:
                    await asyncio.sleep(0.001)
            sink = dispatch.WireSink(s)
            late = asyncio.create_task(sink.generations(s.ring.newest()))
            await asyncio.sleep(0.01)
            assert not late.done()
            await send(ws, "media.frame.meta", seq=19, frame_gen_id=6, focus_gen_id=1)
            assert await late == {"frame_gen_id": 6, "focus_gen_id": 1}
            # It never comes: go on without, the client decides.
            await ws.send(frame(20, "white"))
            async with asyncio.timeout(2):
                while s.ring.newest().seq != 20:
                    await asyncio.sleep(0.001)
            assert await sink.generations(s.ring.newest()) == {}

    asyncio.run(run())


@pytest.mark.parametrize(
    "bad",
    [
        {"frame_gen_id": 1},
        {"focus_gen_id": 1},
        {"frame_gen_id": -1, "focus_gen_id": 0},
        {"frame_gen_id": True, "focus_gen_id": 0},
        {"frame_gen_id": 1.5, "focus_gen_id": 0},
        {"frame_gen_id": "1", "focus_gen_id": 0},
    ],
)
def test_malformed_generations_are_refused(bad):
    async def run():
        async with client() as (_, s):
            with pytest.raises(ValueError, match="invalid frame metadata"):
                await s.receive(json.dumps({"type": "media.frame.meta", "data": {"seq": 17, **bad}}))
            assert not s.stamps_frames and not set(GENS) & s.ring.newest().meta.keys()

    asyncio.run(run())


# ------------------------------------------------------------------ refusals


def test_a_refusal_closes_the_reply_and_plans_again_on_a_newer_frame(monkeypatch):
    planner = use(monkeypatch, 'click 4 6\ntype "x"\npress return\n', "click 8 9\n")

    async def run():
        async with client() as (ws, s):
            await stamped(ws, s, 10, 1)
            await send(ws, "input.text.append", text="test")
            c = await next_line(ws)
            t0 = time.monotonic()
            await answer(ws, c, "window_changed", (12, 2))
            # A frame from before the refusal does not count, whatever its seq.
            await see(ws, 19, (11, 1), "gray")
            await asyncio.sleep(0.1)
            assert len(planner.prompts) == 1
            assert planner.closed_at and planner.closed_at[0] - t0 < 0.1  # not after its 30 s, nor after the frame
            await see(ws, 20, (12, 2), "black")
            again = await next_line(ws)  # `until` fails on any other command: the lines left are gone
            assert again["line"] == "click 8 9"
            assert (again["frame_seq"], again["frame_gen_id"], again["focus_gen_id"]) == (20, 12, 2)
            await answer(ws, again)

    asyncio.run(run())
    assert "another window or dialog has the focus now" in planner.prompts[1]
    assert "gen_id" not in planner.prompts[1]


def test_no_newer_frame_stops_the_task(monkeypatch):
    use(monkeypatch, "click 4 6\n")
    real = dispatch.SessionBrain._fenced_off

    async def quick(self, cmd, error, f):
        wait_for = self.ring.wait_for
        monkeypatch.setattr(self.ring, "wait_for", lambda pred, timeout, **kw: wait_for(pred, 0.05, **kw))
        await real(self, cmd, error, f)

    monkeypatch.setattr(dispatch.SessionBrain, "_fenced_off", quick)

    async def run():
        async with client() as (ws, s):
            await stamped(ws, s, 10, 1)
            await send(ws, "input.text.append", text="test")
            await answer(ws, await next_line(ws), "target_changed", (12, 1))
            await until(ws, "task.updated", state="stopped")

    asyncio.run(run())


def refuse(monkeypatch, replies, answers):
    """Answer each line with a refusal (or run it, for None), each time with a
    fresh frame. Returns (seconds waited before each next plan, brain notes)."""
    use(monkeypatch, *replies)
    slept = []
    real_sleep = asyncio.sleep

    async def sleep(s, *a):
        if s in dispatch.FENCE_BACKOFF_S.values():
            slept.append(s)
            s = 0
        await real_sleep(s, *a)

    monkeypatch.setattr(dispatch.asyncio, "sleep", sleep)

    async def run():
        async with client() as (ws, s):
            s.cfg.max_turns = 20
            await stamped(ws, s, 10, 1)
            await send(ws, "input.text.append", text="test")
            for i, reason in enumerate(answers, 1):
                c = await next_line(ws)
                await see(ws, 18 + i, (10 + i, 1), "black" if i % 2 else "white")
                await answer(ws, c, reason, (10 + i, 1))
            done = await until(ws, "task.updated", state="stopped" if answers[-1] else "done")
            notes = s.tasks.notes(done["task_id"])
            assert not s.pending
            return notes

    return slept, asyncio.run(run())


def test_refused_again_and_again_backs_off_and_then_stops(monkeypatch):
    # The same line every time: a refused line never ran, so it is no repeat.
    slept, notes = refuse(monkeypatch, ["click 4 6\n"] * 10, ["target_changed"] * dispatch.MAX_FENCE_REJECTIONS)
    assert slept == [0.1, 0.2, 0.4]
    assert any("the screen kept changing" in n for n in notes), notes


def test_an_action_that_ran_starts_the_count_again(monkeypatch):
    refused = "target_changed"
    replies = ["click 4 6\n"] * 4 + ["click 4 6\npress a\n"] + ["click 4 7\n"] * 3 + ['done "ok"\n']
    slept, _ = refuse(monkeypatch, replies, [refused] * 4 + [None, refused] + [refused] * 3 + [None])
    assert slept == [0.1, 0.2, 0.1, 0.2]  # 4 in a row, then 4 more: never the 6 that stop it


def test_what_counts_as_a_refusal():
    assert fence_rejected("fence_rejected: window_changed") and fence_rejected("fence_rejected")
    assert not fence_rejected("stale_target") and not fence_rejected(None) and not fence_rejected("x: fence_rejected")


def test_a_routine_hands_over_to_the_planner():
    from freefall.server import routines

    assert routines.fence_rejected is fence_rejected  # as after stale_target: nothing was posted


# ------------------------------------------------------------------ the switch


def test_the_setting_is_checked_and_a_cloned_repo_cannot_turn_it_off(monkeypatch, tmp_path, capsys):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("HOME", str(tmp_path / "home"))
    assert Config().fence == "on"
    monkeypatch.setenv("FREEFALL_FENCE", " Strict ")
    assert load_config(overrides={}).fence == "strict"
    monkeypatch.setenv("FREEFALL_FENCE", "sometimes")
    with pytest.raises(ConfigError, match="fence must be on, strict or off"):
        load_config(overrides={})
    monkeypatch.delenv("FREEFALL_FENCE")
    (tmp_path / "freefall.toml").write_text('fence = "off"\n')
    assert load_config(overrides={}).fence == "on"
    assert "ignoring fence from ./freefall.toml" in capsys.readouterr().err


def test_serve_takes_the_flag():
    from freefall.cli import _config_from_args, build_parser

    parse = build_parser().parse_args
    assert _config_from_args(parse(["serve", "--fence", "strict"])).fence == "strict"
    assert _config_from_args(parse(["serve"])).fence == "on"
    with pytest.raises(SystemExit):
        parse(["serve", "--fence", "sometimes"])
