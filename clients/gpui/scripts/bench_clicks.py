#!/usr/bin/env python3
"""Click precision benchmark matching clients/gpui/app/src/ai.rs exactly.

Generates a 1920x1080 desktop image with 6 known UI targets, resizes it to
1280x720 JPEG (the exact capture format sent by ai.rs), asks each model to
click every target in 1280x720 coordinates, scales back by 1.5x to 1920x1080,
and measures hit-rate, pixel error, latency, and cost.
"""

from __future__ import annotations

import base64
import io
import json
import math
import os
import re
import time
import urllib.error
import urllib.request
from pathlib import Path

from PIL import Image, ImageDraw

REPO_ROOT = Path(__file__).resolve().parents[3]
ENV_PATH = REPO_ROOT / ".env"

ORIG_W, ORIG_H = 1920, 1080
IMG_W, IMG_H = 1280, 720
SX, SY = ORIG_W / IMG_W, ORIG_H / IMG_H

# (name, (x1, y1, x2, y2), fill_rgb, label)
TARGETS = [
    ("icon_x", (18, 96, 82, 144), (35, 39, 48), "X"),
    ("config", (1720, 80, 1860, 130), (94, 155, 255), "CONFIG"),
    ("salvar", (380, 380, 580, 460), (45, 115, 240), "SALVAR"),
    ("busca", (760, 510, 1160, 570), (240, 243, 247), "Buscar..."),
    ("fechar", (1320, 640, 1520, 720), (220, 55, 85), "FECHAR"),
    ("aba2", (60, 960, 160, 1000), (255, 98, 51), "Aba 2"),
]

MODELS = ["deepseek-v4.1-flash", "glm-5.3-flash", "iceman-contributor-free"]


def load_env() -> dict[str, str]:
    env: dict[str, str] = {}
    for raw in ENV_PATH.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line and not line.startswith("#") and "=" in line:
            k, v = line.split("=", 1)
            env[k.strip()] = v.strip().strip('"').strip("'")
    for k in ("OPENAI_COMPATIBLE_API_KEY", "FREEFALL_OPENAI_COMPATIBLE_BASE_URL"):
        if os.environ.get(k):
            env[k] = os.environ[k]
    return env


def build_image_b64() -> str:
    img = Image.new("RGB", (ORIG_W, ORIG_H), (20, 23, 30))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, ORIG_W, 56], fill=(34, 38, 48))
    d.text((24, 22), "Freefall Click Precision Benchmark (1920x1080)", fill=(235, 240, 248))
    for name, (x1, y1, x2, y2), fill, label in TARGETS:
        d.rectangle([x1, y1, x2, y2], fill=fill, outline=(255, 255, 255), width=2)
        cx, cy = (x1 + x2) // 2, (y1 + y2) // 2
        text_color = (20, 24, 30) if name == "busca" else (255, 255, 255)
        d.text((cx - len(label) * 3, cy - 5), label, fill=text_color)
    small = img.resize((IMG_W, IMG_H), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    small.save(buf, format="JPEG", quality=80)
    return base64.b64encode(buf.getvalue()).decode("ascii")


def parse_clicks(text: str) -> list[tuple[int, int]]:
    out = []
    for line in text.splitlines():
        m = re.match(r"^\s*[-*]?\s*click\s+(\d+(?:\.\d+)?)[,\s]+(\d+(?:\.\d+)?)", line.strip(), re.I)
        if m:
            out.append((round(float(m.group(1))), round(float(m.group(2)))))
    return out


def call_model(base_url: str, api_key: str, model: str, b64: str) -> dict:
    sys_prompt = (
        f"You receive a screenshot of exact size {IMG_W}x{IMG_H}. "
        f"Return coordinates STRICTLY in image pixel space (0..{IMG_W}, 0..{IMG_H}). "
        "Output ONLY one line per target, in exact order, using format: click X Y"
    )
    user_prompt = (
        f"[Captura {IMG_W}x{IMG_H}] Retorne exatamente 6 linhas `click X Y` na ordem:\n"
        "1. ícone X (topo esquerdo)\n"
        "2. botão CONFIG (topo direito)\n"
        "3. botão azul SALVAR\n"
        "4. campo branco Buscar...\n"
        "5. botão vermelho FECHAR\n"
        "6. aba laranja Aba 2 (canto inferior esquerdo)"
    )
    payload = json.dumps(
        {
            "model": model,
            "messages": [
                {"role": "system", "content": sys_prompt},
                {
                    "role": "user",
                    "content": [
                        {"type": "text", "text": user_prompt},
                        {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{b64}"}},
                    ],
                },
            ],
            "max_tokens": 2048,
            "temperature": 0.0,
        }
    ).encode("utf-8")
    req = urllib.request.Request(
        base_url.rstrip("/") + "/chat/completions",
        data=payload,
        method="POST",
        headers={
            "Authorization": f"Bearer {api_key}",
            "Content-Type": "application/json",
            "x-opencode-session": "freefall-click-bench",
            "User-Agent": "freefall/0.3.1",
        },
    )
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            body = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        return {"ok": False, "err": f"HTTP {e.code}: {e.read().decode('utf-8', 'replace')[:180]}", "dt": time.perf_counter() - t0}
    except Exception as e:
        return {"ok": False, "err": f"{type(e).__name__}: {e}", "dt": time.perf_counter() - t0}
    dt = time.perf_counter() - t0
    msg = (body.get("choices") or [{}])[0].get("message") or {}
    content = (msg.get("content") or "").strip()
    usage = body.get("usage") or {}
    return {"ok": True, "content": content, "dt": dt, "usage": usage}


def main() -> None:
    env = load_env()
    key = env["OPENAI_COMPATIBLE_API_KEY"]
    base = env.get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL", "https://opencode.ai/zen/go/v1")
    b64 = build_image_b64()

    for model in MODELS:
        print(f"\n=== {model} ===")
        res = call_model(base, key, model, b64)
        if not res["ok"]:
            print(f"ERROR ({res['dt']:.2f}s): {res['err']}")
            continue
        clicks = parse_clicks(res["content"])
        cost = res["usage"].get("cost", "?")
        rtok = (res["usage"].get("completion_tokens_details") or {}).get("reasoning_tokens", 0)
        print(f"latency={res['dt']:.2f}s | reasoning_tokens={rtok} | cost={cost} | parsed={len(clicks)}/6")
        if len(clicks) < 6:
            print("RAW:", repr(res["content"]))
        hits = 0
        dists = []
        for idx, (name, (x1, y1, x2, y2), _, label) in enumerate(TARGETS):
            if idx >= len(clicks):
                print(f"  [{name:7s}] MISSING")
                continue
            ix, iy = clicks[idx]
            rx, ry = round(ix * SX), round(iy * SY)
            cx, cy = (x1 + x2) / 2, (y1 + y2) / 2
            dist = math.hypot(rx - cx, ry - cy)
            inside = x1 <= rx <= x2 and y1 <= ry <= y2
            if inside:
                hits += 1
            dists.append(dist)
            mark = "HIT " if inside else "MISS"
            print(f"  [{name:7s}] {mark} img=({ix:4d},{iy:4d}) -> real=({rx:4d},{ry:4d}) | center=({cx:6.1f},{cy:6.1f}) | err={dist:6.1f}px")
        avg_err = sum(dists) / len(dists) if dists else float("nan")
        print(f"  SUMMARY: hits={hits}/6 ({hits*100/6:.0f}%) | avg_err={avg_err:.1f}px")


if __name__ == "__main__":
    main()
