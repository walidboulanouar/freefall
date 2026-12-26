#!/usr/bin/env python3
"""Diagnostic conversation channel for the Freefall GPUI agent.

Talks to the exact same OpenCode Go model and system prompt used by
`clients/gpui/app/src/ai.rs` so we can verify:
1. Self-report with NO screenshot (reproduces the current blind bug).
2. Grounded vision test with a synthetic 1920x1080 desktop image (known button coords).
3. Action + overlay generation test (`click`, `type`, `press`, `box`, `arrow`, `say`).
4. Interactive chat mode (`--interactive`) with optional `--screenshot` via `grim`.
"""

from __future__ import annotations

import argparse
import base64
import io
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

from PIL import Image, ImageDraw

REPO_ROOT = Path(__file__).resolve().parents[3]
ENV_PATH = REPO_ROOT / ".env"

SYSTEM_PROMPT_DRIVE = """You are Freefall, a desktop automation & overlay assistant running on Linux Wayland (1920x1080).
ALWAYS write ALL visible text (say, label, card, answer) in Brazilian Portuguese (pt-BR).
Respond concisely with overlay and/or REAL desktop action commands, one per line:
- say "mensagem curta em pt-BR"
- box X Y W H "rótulo" color=orange
- circle X Y R "rótulo" color=blue
- arrow X1 Y1 X2 Y2 "rótulo" color=orange
- step K X Y "rótulo" color=green
- label X Y "texto" color=purple
- card X Y "texto" color=cyan
- answer X Y "resumo em markdown em pt-BR"
- move X Y
- click X Y [left|right|middle]
- double X Y
- scroll X Y 0 DY
- type "texto para digitar"
- press KEY   (ex: Return, Escape, Tab, ctrl+l, super+d)

Do NOT output code fences or extra prose."""


def load_env() -> dict[str, str]:
    env: dict[str, str] = {}
    if ENV_PATH.exists():
        for raw in ENV_PATH.read_text(encoding="utf-8").splitlines():
            line = raw.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            env[k.strip()] = v.strip().strip('"').strip("'")
    for k in ("OPENAI_COMPATIBLE_API_KEY", "FREEFALL_OPENAI_COMPATIBLE_BASE_URL", "FREEFALL_PROVIDER"):
        if os.environ.get(k):
            env[k] = os.environ[k]
    return env


def synthetic_desktop_b64() -> str:
    """1920x1080 synthetic desktop with known buttons for coordinate verification."""
    img = Image.new("RGB", (1920, 1080), (24, 28, 38))
    d = ImageDraw.Draw(img)
    # Top bar
    d.rectangle([0, 0, 1920, 64], fill=(38, 42, 54))
    d.text((32, 24), "Freefall Test Window (1920x1080)", fill=(235, 240, 248))
    # Blue "SALVAR" button centered at (480, 420)
    d.rectangle([380, 380, 580, 460], fill=(45, 115, 240))
    d.text((452, 412), "SALVAR", fill=(255, 255, 255))
    # Red "FECHAR" button centered at (1420, 680)
    d.rectangle([1320, 640, 1520, 720], fill=(220, 55, 85))
    d.text((1392, 672), "FECHAR", fill=(255, 255, 255))
    # Input box centered at (960, 540)
    d.rectangle([760, 510, 1160, 570], fill=(245, 247, 250), outline=(120, 130, 150), width=3)
    d.text((780, 532), "Campo de busca", fill=(100, 108, 120))
    # Scale down like Freefall client (max 1280px wide)
    img_small = img.resize((1280, 720), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    img_small.save(buf, format="JPEG", quality=85)
    return base64.b64encode(buf.getvalue()).decode("ascii")


def capture_grim_b64(output: str | None = None, max_width: int = 1280) -> tuple[str, tuple[int, int]]:
    cmd = ["grim"]
    if output:
        cmd.extend(["-o", output])
    cmd.append("-")
    png = subprocess.check_output(cmd, timeout=10)
    img = Image.open(io.BytesIO(png)).convert("RGB")
    orig_size = img.size
    if img.width > max_width:
        nh = round(img.height * (max_width / img.width))
        img = img.resize((max_width, nh), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    img.save(buf, format="JPEG", quality=80)
    return base64.b64encode(buf.getvalue()).decode("ascii"), orig_size


def chat_turn(
    base_url: str,
    api_key: str,
    model: str,
    messages: list[dict],
    max_tokens: int = 2048,
) -> dict:
    payload = json.dumps(
        {
            "model": model,
            "messages": messages,
            "max_tokens": max_tokens,
            "temperature": 0.2,
        }
    ).encode("utf-8")
    req = urllib.request.Request(
        base_url.rstrip("/") + "/chat/completions",
        data=payload,
        method="POST",
        headers={
            "Authorization": f"Bearer {api_key}",
            "Content-Type": "application/json",
            "x-opencode-session": "freefall-diag-channel",
            "User-Agent": "freefall/0.3.1",
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=45) as resp:
            body = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        return {"ok": False, "error": f"HTTP {e.code}: {e.read().decode('utf-8', 'replace')[:300]}"}
    except Exception as e:
        return {"ok": False, "error": f"{type(e).__name__}: {e}"}

    choice = (body.get("choices") or [{}])[0]
    msg = choice.get("message") or {}
    return {
        "ok": True,
        "content": (msg.get("content") or "").strip(),
        "reasoning_len": len((msg.get("reasoning_content") or "").strip()),
        "finish_reason": choice.get("finish_reason"),
        "usage": body.get("usage") or {},
    }


def run_probe(env: dict[str, str], models: list[str]) -> None:
    api_key = env["OPENAI_COMPATIBLE_API_KEY"]
    base_url = env.get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL", "https://opencode.ai/zen/go/v1")
    synth_b64 = synthetic_desktop_b64()

    for model in models:
        print(f"\n==================== MODEL: {model} ====================")

        # Turn 1: No screenshot (exact reproduction of current ai.rs behavior)
        t1_msgs = [
            {"role": "system", "content": SYSTEM_PROMPT_DRIVE},
            {
                "role": "user",
                "content": (
                    "Diagnóstico direto: o que você consegue ver da minha tela AGORA? "
                    "Liste claramente (em um card ou answer) tudo que você consegue fazer "
                    "e o que você NÃO consegue fazer neste momento."
                ),
            },
        ]
        r1 = chat_turn(base_url, api_key, model, t1_msgs)
        print("\n[Turno 1 — SEM screenshot (comportamento atual do app)]")
        print(json.dumps(r1, ensure_ascii=False, indent=2))

        # Turn 2: With synthetic 1920x1080 image (known coordinates!)
        t2_msgs = [
            {"role": "system", "content": SYSTEM_PROMPT_DRIVE},
            {
                "role": "user",
                "content": [
                    {
                        "type": "text",
                        "text": (
                            "Agora estou enviando a captura 1920x1080 da minha tela. "
                            "Informe o que vê, destaque o botão azul SALVAR, clique no botão SALVAR, "
                            "depois clique no Campo de busca e digite 'teste freefall'. "
                            "Use coordenadas na escala 1920x1080."
                        ),
                    },
                    {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{synth_b64}"}},
                ],
            },
        ]
        r2 = chat_turn(base_url, api_key, model, t2_msgs)
        print("\n[Turno 2 — COM imagem sintética 1920x1080 (SALVAR=480,420 | Campo=960,540 | FECHAR=1420,680)]")
        print(json.dumps(r2, ensure_ascii=False, indent=2))


def run_interactive(env: dict[str, str], model: str, send_screen: bool, output: str | None) -> None:
    api_key = env["OPENAI_COMPATIBLE_API_KEY"]
    base_url = env.get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL", "https://opencode.ai/zen/go/v1")
    history: list[dict] = [{"role": "system", "content": SYSTEM_PROMPT_DRIVE}]
    print(f"Canal interativo com Freefall ({model}) | screenshot={send_screen}. Digite 'sair' para encerrar.")
    while True:
        try:
            user_text = input("\nvocê> ").strip()
        except (EOFError, KeyboardInterrupt):
            break
        if not user_text or user_text.lower() in ("sair", "exit", "quit"):
            break
        if send_screen:
            b64, size = capture_grim_b64(output=output)
            content: list[dict] | str = [
                {"type": "text", "text": f"[Tela {size[0]}x{size[1]}] {user_text}"},
                {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{b64}"}},
            ]
        else:
            content = user_text
        history.append({"role": "user", "content": content})
        res = chat_turn(base_url, api_key, model, history)
        if not res["ok"]:
            print(f"ERRO> {res['error']}")
            history.pop()
            continue
        print(f"freefall> (reasoning={res['reasoning_len']} chars, finish={res['finish_reason']})\n{res['content']}")
        history.append({"role": "assistant", "content": res["content"]})


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--interactive", action="store_true", help="Open interactive chat with the agent")
    ap.add_argument("--screenshot", action="store_true", help="Attach a live grim screenshot in interactive mode")
    ap.add_argument("--output", default=None, help="Wayland output name for grim (e.g. eDP-1)")
    ap.add_argument("--models", nargs="+", default=["iceman-contributor-free", "glm-5.3-flash"])
    args = ap.parse_args()

    env = load_env()
    if "OPENAI_COMPATIBLE_API_KEY" not in env:
        sys.exit("OPENAI_COMPATIBLE_API_KEY missing from .env / environment")

    if args.interactive:
        run_interactive(env, args.models[0], args.screenshot, args.output)
    else:
        run_probe(env, args.models)


if __name__ == "__main__":
    main()
