"""Can each tier find the right control, and does it refuse when it should?

    python training/fastpath/bench_locate.py make  --out DIR              render the test screens
    python training/fastpath/bench_locate.py book  --out DIR --book BOOK  every item, no model
    python training/fastpath/bench_locate.py model --out DIR --spec ollama:NAME [--per 8]
    python training/fastpath/bench_locate.py report --out DIR

Test seeds are 0-99; the book's replay seeds start at 100. Screens are synthetic.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import random
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from freefall.capture.gate import encode_jpeg
from freefall.types import Frame
from record import EDGE, K, frame
from synth import APPS, CONDITIONS, H, KNOWN, REFUSE, UNSEEN, W, Desk, at, controls, spec

SIZE = (EDGE, round(EDGE * H / W))


def render(app: str, out: Path) -> list[dict]:
    desk, items = Desk(), []
    for n, cond in enumerate(CONDITIONS if app in KNOWN else ("same", "missing")):
        per_control = cond in ("missing", "disabled", "twin")
        for i, c in enumerate(controls(app)):
            if per_control or i == 0:
                truth = desk("build", spec=spec(app, cond, n, c["id"]))
                name = f"{app}-{cond}-{c['id'] if per_control else 'all'}.jpg"
                (out / "frames" / name).write_bytes(encode_jpeg(frame(desk), 85))
            items.append(dict(id=f"{app}/{cond}/{c['id']}", app=app, cond=cond, control=c["id"], target=c["target"],
                              kind=c["kind"], frame=name, truth=truth, want=None if cond in REFUSE else c["id"]))  # fmt: skip
    desk.close()
    return items


def outcome(item: dict, point) -> str:
    """right | wrong (would hit another control) | miss (empty space) | refused."""
    if point is None:
        return "refused"
    hit = at(item["truth"], (point[0] + 0.5) / K, (point[1] + 0.5) / K)
    if hit is not None and hit == item["want"]:
        return "right"
    return "wrong" if hit else "miss"


def load(a) -> list[dict]:
    return [json.loads(line) for line in open(a.out / "items.jsonl")]


def fr(a, item) -> Frame:
    return Frame((a.out / "frames" / item["frame"]).read_bytes(), *SIZE, 0.0)


def book_part(args) -> list[dict]:
    from freefall.fastpath.book import Book
    from freefall.fastpath.match import Scene
    from freefall.fastpath.pointer import picture

    a, items = args
    book, rows = Book.load(a.book), []
    for it in items:
        f = fr(a, it)
        t0 = time.perf_counter()
        hit = book.find(Scene(picture(f)), it["target"])
        ms = (time.perf_counter() - t0) * 1000
        rows.append(dict(id=it["id"], tier="book", ms=ms, outcome=outcome(it, hit and (hit.x, hit.y))))
    return rows


async def model(a, items: list[dict]) -> None:
    from freefall.config import Config
    from freefall.fastpath.pointer import ModelGrounder, agree
    from freefall.providers import get_provider

    cfg = Config(
        base_urls={
            **Config().base_urls,
            "ollama": f"http://127.0.0.1:{a.port}/v1",
            "openai-compatible": f"http://127.0.0.1:{a.port}/v1",
        }
    )
    g = ModelGrounder(get_provider(a.spec, cfg))
    path = a.out / f"model-{a.spec.split('/')[-1].replace(':', '_')}{a.tag}.jsonl"
    done = {json.loads(x)["id"] for x in open(path)} if path.exists() else set()
    await g.look(items[0]["target"], fr(a, items[0]), a.edge)  # load it first; not scored
    with open(path, "a") as fh:
        for it in items:
            if it["id"] in done:
                continue
            f = fr(a, it)
            one = await g.look(it["target"], f, a.edge)
            two = await g.again(it["target"], f, one.point) if one.point else None
            row = dict(id=it["id"], tier=a.spec, first=one.first_ms, rest=one.rest_ms, reply=one.reply,
                       single=outcome(it, one.point), ms=one.first_ms + one.rest_ms)  # fmt: skip
            if two:
                row.update(zoom_ms=two.first_ms + two.rest_ms, zoom_reply=two.reply, zoom=outcome(it, two.point))
            row["checked"] = outcome(it, two.point if two and agree(one, two) else None)
            fh.write(json.dumps(row) + "\n")
            fh.flush()


def sample(items: list[dict], per: int) -> list[dict]:
    """The same stratified sample for every model: `per` items a condition, unseen apps doubled."""
    r, out = random.Random(20261223), []
    for cond in CONDITIONS:
        out += r.sample([i for i in items if i["cond"] == cond and i["app"] in KNOWN], per)
    for cond, n in (("same", per * 2), ("missing", per)):
        out += r.sample([i for i in items if i["cond"] == cond and i["app"] in UNSEEN], n)
    return out


def pct(v: list[float], p: float) -> float:
    v = sorted(v)
    return v[min(len(v) - 1, int(p * len(v)))]


def tally(rows: list[tuple[dict, str]]) -> str:
    """Right clicks on clickable items, wrong clicks on all, right refusals."""
    can = [o for i, o in rows if i["want"]]
    cannot = [o for i, o in rows if not i["want"]]
    wrong = sum(o == "wrong" for _, o in rows)
    return (f"{can.count('right')}/{len(can)} | {can.count('refused')} | {wrong}/{len(rows)} | "
            f"{sum(o == 'miss' for _, o in rows)} | {cannot.count('refused')}/{len(cannot)}")  # fmt: skip


def report(a) -> None:
    items = {i["id"]: i for i in load(a)}
    head = "| right clicks | refused though clickable | wrong target | empty space | right refusals |"
    book = [json.loads(x) for x in open(a.out / "book.jsonl")]
    print(f"### Control book\n\n| condition {head} p50 / p95 ms |\n|---|---|---|---|---|---|---|")
    groups = [
        (c, [r for r in book if items[r["id"]]["cond"] == c and items[r["id"]]["app"] in KNOWN]) for c in CONDITIONS
    ]
    groups += [("unseen apps", [r for r in book if items[r["id"]]["app"] in UNSEEN]), ("all", book)]
    for name, rows in groups:
        ms = [r["ms"] for r in rows]
        print(
            f"| {name} | {tally([(items[r['id']], r['outcome']) for r in rows])} | {pct(ms, 0.5):.0f} / {pct(ms, 0.95):.0f} |"
        )
    print(f"\n### Models, same sample for each\n\n| tier {head} p50 / p95 s |\n|---|---|---|---|---|---|---|")
    chosen = {i["id"] for i in sample(list(items.values()), a.per)}
    rows = [r for r in book if r["id"] in chosen]
    print(f"| book alone | {tally([(items[r['id']], r['outcome']) for r in rows])} | - |")
    for p in sorted(a.out.glob("model-*.jsonl")):
        rows = [json.loads(x) for x in open(p)]
        rows = [r for r in rows if r["id"] in chosen]
        name = p.stem.removeprefix("model-")
        one = [r["ms"] / 1000 for r in rows]
        two = [(r["ms"] + r.get("zoom_ms", 0)) / 1000 for r in rows]
        print(
            f"| {name}, one look | {tally([(items[r['id']], r['single']) for r in rows])} | {pct(one, 0.5):.2f} / {pct(one, 0.95):.2f} |"
        )
        print(
            f"| {name}, two looks agree | {tally([(items[r['id']], r['checked']) for r in rows])} | {pct(two, 0.5):.2f} / {pct(two, 0.95):.2f} |"
        )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("do", choices=("make", "book", "model", "report"))
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--book", type=Path)
    ap.add_argument("--spec")
    ap.add_argument("--edge", type=int, default=768, help="long edge of the first look")
    ap.add_argument("--tag", default="")
    ap.add_argument("--per", type=int, default=8)
    ap.add_argument("--port", type=int, default=11435)
    a = ap.parse_args()
    if a.do == "make":
        (a.out / "frames").mkdir(parents=True, exist_ok=True)
        with ProcessPoolExecutor(len(APPS)) as pool:
            rows = [r for part in pool.map(render, APPS, [a.out] * len(APPS)) for r in part]
        (a.out / "items.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
        print(len(rows), "items")
    elif a.do == "book":
        items = load(a)
        with ProcessPoolExecutor(4) as pool:
            rows = [r for part in pool.map(book_part, [(a, items[i::4]) for i in range(4)]) for r in part]
        (a.out / "book.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
    elif a.do == "model":
        asyncio.run(model(a, sample(load(a), a.per)))
    else:
        report(a)


if __name__ == "__main__":
    main()
