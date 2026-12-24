"""Demonstrate each known control once on a synthetic screen, then keep only what replays.

    python training/fastpath/record.py --out training/fastpath/out

Writes `book.json` (the fast path's known controls) and `demos.jsonl` (one row per
demonstrated click: instruction, screen before, point, screen after, provenance).
A control goes in the book only if its picture is found at the right place on every
replay screen, and is not found once the control is removed or greyed out. Anything
else is left to the models. Replay seeds (100+) are never used by the test (0-99).
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import io
import json
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from freefall.capture.gate import downscale, encode_jpeg
from freefall.fastpath.book import FORMAT, Book
from freefall.fastpath.match import Scene, pixels
from synth import H, KNOWN, SYNTHETIC, W, Desk, at, controls, spec
from PIL import Image

SOURCE = dict(synthetic=True, patient_free=True, generator=SYNTHETIC)
EDGE = 1280  # what Freefall captures at
K = EDGE / W
PADS = (3, 7, 12, 18, 26)
REACH = (0, 34, 80)  # px more to the right: a checkbox is known by the words beside it


def frame(desk: Desk) -> Image.Image:
    """What the brain would get: downscaled, JPEG, decoded again."""
    return Image.open(io.BytesIO(encode_jpeg(downscale(desk.shot(), EDGE), 70))).convert("RGB")


def png(im: Image.Image) -> str:
    buf = io.BytesIO()
    im.save(buf, "PNG")
    return base64.b64encode(buf.getvalue()).decode()


def cut(im: Image.Image, t: dict, pad: int, reach: int = 0) -> tuple[Image.Image, int, int]:
    x0, y0 = max(0, round(t["x"] * K) - pad), max(0, round(t["y"] * K) - pad)
    x1, y1 = (
        min(im.width, round((t["x"] + t["w"]) * K) + pad + reach),
        min(im.height, round((t["y"] + t["h"]) * K) + pad),
    )
    return im.crop((x0, y0, x1, y1)), round((t["x"] + t["w"] / 2) * K) - x0, round((t["y"] + t["h"] / 2) * K) - y0


def record(app: str, out: Path) -> tuple[dict, list[dict], list[str]]:
    desk, demos, dropped = Desk(), [], []
    truth = {t["id"]: t for t in desk("build", spec=spec(app, "same", 0))}
    base = frame(desk)
    # The window title names the app whatever else changes on the screen.
    mid = dict(x=60 + 640 - 70, y=43, w=140, h=22)
    landmark, *_ = cut(base, mid, 0)
    good = []  # (scene, truth) the control must be found on
    for cond, seed in [("same", 100), ("newdata", 100), ("newdata", 101), ("moved", 100), ("moved", 101), ("resized", 100)]:  # fmt: skip
        t = {x["id"]: x for x in desk("build", spec=spec(app, cond, seed))}
        good.append((Scene(frame(desk)), t))
    kept = []
    for c in controls(app):
        bad = []
        for cond in ("missing", "disabled"):
            desk("build", spec=spec(app, cond, 100, c["id"]))
            bad.append(Scene(frame(desk)))
        for reach, pad in ((r, p) for r in REACH for p in PADS):
            patch, dx, dy = cut(base, truth[c["id"]], pad, reach)
            arr = pixels(patch)
            ok = all(
                (hit := s.only(arr)) and at(list(t.values()), (hit.x + dx + 0.5) / K, (hit.y + dy + 0.5) / K) == c["id"]
                for s, t in good
            ) and not any(s.find(arr) for s in bad)
            if ok:
                kept.append(dict(name=c["label"], patch=png(patch), at=[dx, dy], pad=pad))
                break
        else:
            dropped.append(f"{app}: {c['label']}")
        # The demonstration itself: a real click on the offscreen page.
        desk("build", spec=spec(app, "same", 0))
        before = frame(desk)
        t = truth[c["id"]]
        x, y = t["x"] + t["w"] / 2, t["y"] + t["h"] / 2
        for kind in ("down", "up"):
            desk("mouse", kind=kind, x=x, y=y)
        hit = desk("log")[-1]["id"]

        time.sleep(0.12)
        after = frame(desk)
        if hit != c["id"] or before.tobytes() == after.tobytes():
            raise SystemExit(f"demonstration failed on {app}: {c['label']}")
        names = []
        for _tag, im in (("before", before), ("after", after)):
            raw = encode_jpeg(im, 85)
            n = f"demo/{hashlib.sha256(raw).hexdigest()[:16]}.jpg"
            (out / n).write_bytes(raw)
            names.append(n)
        demos.append(dict(app=app, instruction=f"Click {c['target']}", before=names[0], after=names[1],
                          point=[round(x * K), round(y * K)], size=[before.width, before.height],
                          box=[round(t[k] * K, 1) for k in "xywh"], source=SOURCE))  # fmt: skip
    desk.close()
    print(app, "kept", len(kept), "of", len(controls(app)), flush=True)
    screen = dict(app=app, size=[EDGE, round(EDGE * H / W)], landmark=png(landmark), controls=kept)
    return screen, demos, dropped


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", type=Path, required=True)
    a = ap.parse_args()
    (a.out / "demo").mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor(len(KNOWN)) as pool:
        parts = list(pool.map(record, KNOWN, [a.out] * len(KNOWN)))
    book = dict(format=FORMAT, source=SOURCE, screens=[p[0] for p in parts])
    Book.read(book)  # the loader must accept what this wrote
    (a.out / "book.json").write_text(json.dumps(book))
    (a.out / "demos.jsonl").write_text("".join(json.dumps(d) + "\n" for p in parts for d in p[1]))
    print("dropped (left to the models):", [d for p in parts for d in p[2]] or "none")


if __name__ == "__main__":
    main()
