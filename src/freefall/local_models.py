"""Local models that are actually on this Mac: running servers and installed speech.

A person setting Freefall up would look at what is already running, prefer a
vision model that can see the screen, and only then fall back to another
pulled model. Incomplete speech folders are left out.
"""

from __future__ import annotations

from typing import Any

from .audio import local_speech
from .first_model import VISION_HINTS, vision_model

SERVERS = ("ollama", "lmstudio", "vllm")
SERVER_NAMES = {"ollama": "Ollama", "lmstudio": "LM Studio", "vllm": "vLLM"}
SPEECH_SPECS = ("whisper:turbo", "whisper:small", "parakeet:v3", "canary:180m-flash")


def _ids(payload: Any) -> list[str]:
    if not isinstance(payload, dict):
        return []
    rows = payload.get("data")
    if not isinstance(rows, list):
        return []
    out: list[str] = []
    for row in rows:
        if isinstance(row, dict) and row.get("id"):
            name = str(row["id"])
            if name not in out:
                out.append(name)
    return out


def _ollama_loaded(client, origin: str) -> list[str]:
    try:
        r = client.get(origin.rstrip("/") + "/api/ps")
        if r.status_code != 200:
            return []
        rows = (r.json() or {}).get("models") or []
    except Exception:
        return []
    out: list[str] = []
    for row in rows:
        if not isinstance(row, dict):
            continue
        name = str(row.get("name") or row.get("model") or "")
        if name and name not in out:
            out.append(name)
    return out


def _origin(base: str) -> str:
    base = base.rstrip("/")
    return base[:-3] if base.endswith("/v1") else base


def probe_server(vendor: str, base_url: str, client) -> dict:
    """One local OpenAI-compatible server: running or not, models, loaded names."""
    url = base_url.rstrip("/") + "/models"
    models: list[str] = []
    running = False
    try:
        r = client.get(url)
        running = r.status_code == 200
        if running:
            models = _ids(r.json())
    except Exception:
        running = False
    loaded = _ollama_loaded(client, _origin(base_url)) if vendor == "ollama" and running else []
    return {
        "vendor": vendor,
        "name": SERVER_NAMES.get(vendor, vendor),
        "running": running,
        "models": models,
        "loaded": loaded,
        "url": base_url.rstrip("/"),
    }


def installed_speech() -> list[str]:
    return [spec for spec in SPEECH_SPECS if local_speech.installed(spec)]


def inventory(cfg, client=None) -> dict:
    """Everything a person would see before picking a local model."""
    import httpx

    own = client is None
    client = client or httpx.Client(timeout=1.0, trust_env=False)
    try:
        servers = []
        for vendor in SERVERS:
            try:
                base = cfg.base_url(vendor)
            except Exception:
                continue
            servers.append(probe_server(vendor, base, client))
    finally:
        if own:
            client.close()
    speech = installed_speech()
    ollama = next((s["models"] for s in servers if s["vendor"] == "ollama"), [])
    loaded = [name for s in servers for name in s["loaded"]]
    choices = []
    for server in servers:
        for name in server["models"]:
            choices.append(
                {
                    "vendor": server["vendor"],
                    "model": name,
                    "spec": f"{server['vendor']}:{name}",
                    "running": name in server["loaded"] or (server["running"] and server["vendor"] != "ollama" and name in server["models"]),
                    "loaded": name in server["loaded"],
                    "vision": _looks_vision(name),
                }
            )
    picked = pick(choices, speech, getattr(cfg, "provider", ""), getattr(cfg, "stt", ""))
    from .audio import tts

    talking = tts.english_voices()
    picked["tts"] = tts.default_voice()
    urdu_voice = "Piper Fasih" if tts.urdu_available() else ""
    return {
        "planner": getattr(cfg, "provider", ""),
        "speech": getattr(cfg, "stt", ""),
        "language": getattr(cfg, "stt_language", ""),
        "ollama": ollama,
        "speech_installed": speech,
        "tts": talking,
        "tts_urdu": urdu_voice,
        "tts_voice": urdu_voice if getattr(cfg, "stt_language", "") == "ur" and urdu_voice else picked["tts"],
        "loaded": loaded,
        "servers": servers,
        "choices": choices,
        "connect": picked,
    }


def _looks_vision(name: str) -> bool:
    low = name.lower()
    return any(h in low for h in VISION_HINTS)


def pick(choices: list[dict], speech: list[str], current_planner: str = "", current_speech: str = "") -> dict:
    """Connect the way a person would: keep a working pick, else a loaded
    vision model, else an installed vision model, else the first model."""
    specs = {c["spec"]: c for c in choices}
    planner = current_planner if current_planner in specs else ""
    if not planner:
        loaded_vision = [c for c in choices if c.get("loaded") and c.get("vision")]
        if loaded_vision:
            planner = loaded_vision[0]["spec"]
        else:
            names_by_vendor: dict[str, list[str]] = {}
            for c in choices:
                names_by_vendor.setdefault(c["vendor"], []).append(c["model"])
            for vendor in SERVERS:
                vision = vision_model(names_by_vendor.get(vendor) or [])
                if vision:
                    planner = f"{vendor}:{vision}"
                    break
            if not planner and choices:
                planner = choices[0]["spec"]
    speech_spec = current_speech if current_speech in speech else ""
    if not speech_spec:
        if "whisper:turbo" in speech:
            speech_spec = "whisper:turbo"
        elif speech:
            speech_spec = speech[0]
    return {"planner": planner, "speech": speech_spec}
