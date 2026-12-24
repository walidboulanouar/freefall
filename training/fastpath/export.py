"""Training rows for a small grounder, from the same synthetic screens.

    python training/fastpath/export.py --out DIR [--per 6]

Chat rows in the shape `mlx_vlm` LoRA training reads: one picture, one question,
one answer on the 0-1000 grid, or NOT_VISIBLE when the control is gone or greyed
out. A third of the rows are refusals, because that is what the stock models get
wrong. Splits never share a screen seed or, for `unseen`, an app:

    train   known apps, seeds 1000-4999
    valid   known apps, seeds 5000-5999
    unseen  the two held-out apps
Benchmark seeds (0-99) and the book's replay seeds (100-) are in none of them.
"""

from __future__ import annotations

import argparse
import json
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from freefall.capture.gate import encode_jpeg
from freefall.fastpath.pointer import _ASK, ABSENT
from record import EDGE, K, frame
from synth import APPS, REFUSE, SYNTHETIC, UNSEEN, H, W, Desk, controls, spec

SHOW = ("newdata", "moved", "resized", "dark", "zoom", "twin")


def rows(app: str, out: Path, per: int) -> list[dict]:
    desk, made = Desk(), []
    size = (EDGE, round(EDGE * H / W))
    splits = (("unseen", 6000, per),) if app in UNSEEN else (("train", 1000, per), ("valid", 5000, max(1, per // 4)))
    for split, first, n in splits:
        for i, c in enumerate(controls(app)):
            for j in range(n):
                cond = REFUSE[(i + j) % 2] if (i + j) % 3 == 2 else SHOW[(i + j) % len(SHOW)]
                seed = first + i * 40 + j
                truth = desk("build", spec=spec(app, cond, seed, c["id"]))
                name = f"{split}-{app}-{c['id']}-{seed}.jpg"
                (out / "images" / name).write_bytes(encode_jpeg(frame(desk), 85))
                answer = ABSENT
                if cond not in REFUSE:
                    t = next(t for t in truth if t["id"] == c["id"])
                    x = round((t["x"] + t["w"] / 2) * K / size[0] * 1000)
                    y = round((t["y"] + t["h"] / 2) * K / size[1] * 1000)
                    answer = json.dumps({"x": x, "y": y})
                ask = [{"type": "image"}, {"type": "text", "text": _ASK.format(target=c["target"])}]
                made.append(dict(id=name[:-4], split=split, kind=cond, source=SYNTHETIC, images=[f"images/{name}"],
                                 messages=[dict(role="user", content=ask),
                                           dict(role="assistant", content=[{"type": "text", "text": answer}])]))  # fmt: skip
    desk.close()
    return made


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--per", type=int, default=6, help="rows a control")
    a = ap.parse_args()
    if a.per > 40:
        raise SystemExit("--per is at most 40, so that no two controls share a seed")
    (a.out / "images").mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor(3) as pool:
        made = [r for part in pool.map(rows, APPS, [a.out] * len(APPS), [a.per] * len(APPS)) for r in part]
    for split in ("train", "valid", "unseen"):
        part = [r for r in made if r["split"] == split]
        (a.out / f"{split}.jsonl").write_text("".join(json.dumps(r) + "\n" for r in part))
        refusals = sum(r["kind"] in REFUSE for r in part)
        print(split, len(part), "rows,", refusals, "refusals", dict(Counter(r["kind"] for r in part)))


if __name__ == "__main__":
    main()
