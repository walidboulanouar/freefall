"""Whole steps on a synthetic desktop: capture, find, gate, click, check the screen.

    python training/fastpath/bench_loop.py --book BOOK --out FILE [--small SPEC --large SPEC] [--arm NAME]

The real Brain, safety gate, executor and frame ring run; only the ends are
synthetic. The planner is scripted (one `point` line a step), so planner time is
NOT in these numbers. Clicks go to an offscreen browser, never to this Mac.
What happened is read from the page itself, not from what Freefall reported.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import random
import tempfile
import threading
import time
from pathlib import Path

import numpy as np
from freefall.act.executor import Executor
from freefall.brain.loop import Brain, BrainConfig
from freefall.capture.gate import downscale, encode_jpeg
from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.config import Config
from freefall.fastpath.book import Book
from freefall.fastpath.pointer import FastPointer, ModelGrounder
from freefall.providers import get_provider
from freefall.providers.fake import FakeProvider
from freefall.safety import acting
from freefall.safety.gate import SafetyGate
from freefall.safety.killswitch import KillSwitch
from freefall.types import DisplayGeometry, Frame
from record import EDGE
from synth import KNOWN, UNSEEN, H, W, Desk, controls, spec


class PageBackend:
    """Mouse events go to the offscreen page. Everything else is refused."""

    name = "synthetic-page"

    def __init__(self, desk: Desk):
        self.desk, self.downs = desk, 0

    def post(self, e) -> None:
        kind = {"mouse_move": "move", "mouse_down": "down", "mouse_up": "up"}.get(e.kind)
        if kind is None:
            raise RuntimeError(f"unexpected event {e.kind}")
        self.downs += kind == "down"
        self.desk("mouse", kind=kind, x=e.x, y=e.y)


class MacGate:
    """The Mac app's FrameGate.swift: 256 x 160 luma points, any point moving by
    more than 6 is a change; a heartbeat every second. Not the Python capture's
    ChangeGate, whose small thumbnail misses a ticked box."""

    def __init__(self):
        self.last, self.sent = None, -9.0

    def check(self, im, t: float) -> tuple[bool, bool]:
        w, h = im.size
        xs = np.minimum(w - 1, (np.arange(256) * w + w // 2) // 256)
        ys = np.minimum(h - 1, (np.arange(160) * h + h // 2) // 160)
        grid = np.asarray(im.convert("L"), dtype=np.int16)[np.ix_(ys, xs)]
        changed = self.last is None or bool((np.abs(grid - self.last) > 6).any())
        if changed:
            self.last = grid
        keep = changed or t - self.sent >= 1.0
        if keep:
            self.sent = t
        return keep, changed


class Camera(threading.Thread):
    """Grab, downscale, encode, change-gate, push: the client's capture loop."""

    def __init__(self, desk: Desk, ring: FrameRing, clock: SessionClock):
        super().__init__(daemon=True)
        self.desk, self.ring, self.clock = desk, ring, clock
        self.on, self.shot_ms, self.prep_ms = True, [], []

    def run(self) -> None:
        gate = MacGate()
        while self.on:
            a = time.perf_counter()
            im = self.desk.shot()
            b = time.perf_counter()
            small = downscale(im, EDGE)
            jpeg = encode_jpeg(small, 70)
            self.shot_ms.append((b - a) * 1000)
            self.prep_ms.append((time.perf_counter() - b) * 1000)
            t = self.clock.now()
            keep, changed = gate.check(small, t)
            if keep:
                geo = DisplayGeometry(1, 0, 0, W, H, 2.0)
                self.ring.push(Frame(jpeg, *small.size, t, display=geo, changed=changed))
            time.sleep(0.05)


class Timed:
    """The pointer, with each step's time split up."""

    name = "fast"

    def __init__(self, inner: FastPointer):
        self.inner, self.rows = inner, []

    async def point(self, text, *, dispatch, **kw):
        spent, grounds = [], []
        real = self.inner.ground

        async def ground(*a, **k):
            t = time.perf_counter()
            g = await real(*a, **k)
            grounds.append((g, (time.perf_counter() - t) * 1000))
            return g

        async def sent(line):
            t = time.perf_counter()
            ok = await dispatch(line)
            spent.append((time.perf_counter() - t) * 1000)
            return ok

        self.inner.ground = ground
        t0 = time.perf_counter()
        try:
            res = await self.inner.point(text, dispatch=sent, **kw)
        finally:
            self.inner.ground = real
        total = (time.perf_counter() - t0) * 1000
        find, act = sum(ms for _, ms in grounds), sum(spent)
        self.rows.append(dict(text=text, status=res.status, tier=grounds[-1][0].tier if grounds else "none",
                              looks=sum(len(g.looks) for g, _ in grounds), total=total, find=find, act=act,
                              check=total - find - act, clicks=len(spent)))  # fmt: skip
        return res


async def one(desk: Desk, pointer: FastPointer, app: str, cond: str, seed: int, target: dict) -> dict:
    desk("build", spec=spec(app, cond, seed, target["id"]))
    before = json.dumps(desk("state"), sort_keys=True)
    clock, ks, ring = SessionClock(), KillSwitch(), FrameRing()
    camera, backend, timed = Camera(desk, ring, clock), PageBackend(desk), Timed(pointer)
    camera.start()
    while ring.newest() is None:
        await asyncio.sleep(0.01)
    brain = Brain(
        provider=FakeProvider(script=[f'point "Click {target["target"]}"\n', "stop\n"]),
        decider=None,
        ring=ring,
        executor=Executor(backend, clock, ks),
        gate=SafetyGate(None, live=True, confirm=None),
        clock=clock,
        killswitch=ks,
        config=BrainConfig(max_turns=1, dry_run=False, verify_done=False),
        printer=lambda msg: None,
        pointer=timed,
    )
    await brain.run(f"Click {target['target']}")
    await asyncio.sleep(0.1)
    camera.on = False
    camera.join()
    hits = [h["id"] for h in desk("log")]
    row = timed.rows[0] if timed.rows else dict(status="not run", total=0, find=0, act=0, check=0, tier="none", looks=0)
    want = None if cond in ("missing", "disabled") else target["id"]
    row.update(app=app, cond=cond, control=target["id"], downs=backend.downs, hits=hits,
               changed=json.dumps(desk("state"), sort_keys=True) != before,
               shot=sum(camera.shot_ms) / len(camera.shot_ms), prep=sum(camera.prep_ms) / len(camera.prep_ms))  # fmt: skip
    if not backend.downs:
        row["outcome"] = "refused"
    elif want and hits == [want]:
        row["outcome"] = "right"
    else:
        row["outcome"] = "wrong" if hits else "miss"
    row["honest"] = (row["status"] == "done") == row["changed"]
    return row


def cases(n: int, seed: int) -> list[tuple]:
    r = random.Random(seed)
    out = []
    for i in range(n):
        app = r.choice(UNSEEN if i % 4 == 3 else KNOWN)
        cond = ("same", "newdata", "moved", "resized", "twin", "missing", "disabled", "dark")[i % 8]
        out.append((app, cond, r.randrange(0, 100), r.choice(controls(app))))
    return out


async def run(a) -> list[dict]:
    cfg = Config(base_urls={**Config().base_urls, "ollama": f"http://127.0.0.1:{a.port}/v1",
                            "openai-compatible": f"http://127.0.0.1:{a.small_port}/v1"})  # fmt: skip
    model = lambda s: ModelGrounder(get_provider(s, cfg)) if s else None  # noqa: E731
    pointer = FastPointer(Book.load(a.book) if a.book else None, model(a.small), model(a.large))
    # As the tests do: these clicks never reach this Mac, so they must not hold
    # the one-agent lock and keep the user's own Freefall from acting.
    lock = Path(tempfile.mkdtemp()) / acting.FILE_NAME
    acting.lock_path = lambda: lock
    desk, rows = Desk(), []
    for g in (pointer.small, pointer.large):  # load it first; not scored
        if g:
            desk("build", spec=spec("ledger", "same", 0))
            im = downscale(desk.shot(), EDGE)
            await g.look("the Save button", Frame(encode_jpeg(im, 70), *im.size, 0.0))
    t0 = time.perf_counter()
    for c in cases(a.n, a.seed):
        if time.perf_counter() - t0 > a.budget:
            break
        rows.append(dict(await one(desk, pointer, *c), arm=a.arm))
    desk.close()
    return rows


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--book", type=Path)
    ap.add_argument("--small", default="")
    ap.add_argument("--large", default="")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--arm", required=True)
    ap.add_argument("-n", type=int, default=48)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--budget", type=float, default=80, help="seconds; stops between steps")
    ap.add_argument("--port", type=int, default=11435)
    ap.add_argument("--small-port", type=int, default=11436)
    a = ap.parse_args()
    rows = asyncio.run(run(a))
    with open(a.out, "a") as fh:
        fh.writelines(json.dumps(r) + "\n" for r in rows)
    v = lambda k, p: sorted(r[k] for r in rows)[min(len(rows) - 1, int(p * len(rows)))]  # noqa: E731
    count = {o: sum(r["outcome"] == o for r in rows) for o in ("right", "refused", "miss", "wrong")}
    print(a.arm, len(rows), "steps", count, "repeat clicks", sum(max(0, r["downs"] - 1) for r in rows),
          "honest", sum(r["honest"] for r in rows), {k: f"{v(k, 0.5):.0f}/{v(k, 0.95):.0f}" for k in ("total", "find", "act", "check", "shot", "prep")})  # fmt: skip


if __name__ == "__main__":
    main()
