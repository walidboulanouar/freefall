"""On-device talking voices. macOS `say` stays on this Mac.

Speech-to-text hears the user. These voices answer out loud, including on
the phone call page. Nothing is sent to a cloud speech service.
"""

from __future__ import annotations

import asyncio
import re
import shutil
import subprocess
import tempfile
import wave
from pathlib import Path

RATE = 24_000
_LINE = re.compile(r"^(.+?)\s+([a-z]{2}_[A-Z]{2})\s+#")
_URDU = re.compile(r"[\u0600-\u06FF]")


def wants_urdu(language: str = "", text: str = "") -> bool:
    """True when speech should be heard and answered in Urdu."""
    if (language or "").strip().lower().startswith("ur"):
        return True
    return bool(_URDU.search(text or ""))
_PIPER_VOICE = None
_VOICE_CACHE: list[dict] | None = None
# Novelty effects stay installed, but a call should use a speaking voice.
_TALKING = (
    "Samantha", "Daniel", "Karen", "Moira", "Rishi", "Tessa", "Tara", "Fred",
    "Kathy", "Nicky", "Alex", "Allison", "Ava", "Susan", "Tom", "Kate",
)


def available() -> bool:
    return shutil.which("say") is not None


def voices() -> list[dict]:
    """Installed talking voices: name, language."""
    global _VOICE_CACHE
    if _VOICE_CACHE is not None:
        return _VOICE_CACHE
    if not available():
        return []
    try:
        raw = subprocess.check_output(["say", "-v", "?"], text=True, timeout=12)
    except (OSError, subprocess.SubprocessError):
        return []
    out: list[dict] = []
    seen: set[str] = set()
    for line in raw.splitlines():
        m = _LINE.match(line.strip())
        if not m:
            continue
        name, lang = m.group(1).strip(), m.group(2)
        key = name.split(" (", 1)[0]
        if key in seen:
            continue
        seen.add(key)
        out.append({"name": name, "lang": lang, "short": key})
    if out:
        _VOICE_CACHE = out
    return out


def english_voices() -> list[str]:
    names = [v["short"] for v in voices() if v["lang"].startswith("en_")]
    preferred = [n for n in _TALKING if n in names]
    return preferred or names


def default_voice() -> str:
    names = english_voices() or [v["short"] for v in voices()]
    for cand in ("Samantha", "Daniel", "Karen", "Moira", "Rishi", "Alex"):
        if cand in names:
            return cand
    return names[0] if names else ""


def urdu_model_path() -> Path:
    return Path.home() / "Library/Application Support/Freefall/models/piper-ur-fasih/ur_PK-fasih-medium.onnx"


def urdu_available() -> bool:
    path = urdu_model_path()
    return path.is_file() and path.with_suffix(path.suffix + ".json").is_file()


def _resample_pcm16(pcm: bytes, src: int, dst: int) -> bytes:
    if src == dst or not pcm:
        return pcm
    import array

    samples = array.array("h")
    samples.frombytes(pcm[: len(pcm) // 2 * 2])
    if not samples:
        return b""
    n = max(1, int(len(samples) * dst / src))
    out = array.array("h")
    last = len(samples) - 1
    for i in range(n):
        pos = i * src / dst
        left = min(int(pos), last)
        right = min(left + 1, last)
        frac = pos - left
        out.append(int(samples[left] * (1 - frac) + samples[right] * frac))
    return out.tobytes()


def speak_urdu_pcm(text: str, rate: int = RATE) -> bytes:
    """Urdu speech from the local Piper Fasih voice. Empty when the model is missing."""
    global _PIPER_VOICE
    words = " ".join((text or "").split())
    model = urdu_model_path()
    if not words or not urdu_available():
        return b""
    try:
        from piper import PiperVoice
    except ImportError:
        return b""
    if _PIPER_VOICE is None:
        _PIPER_VOICE = PiperVoice.load(str(model), str(model) + ".json")
    chunks = []
    src = 22050
    for chunk in _PIPER_VOICE.synthesize(words[:400]):
        src = chunk.sample_rate
        chunks.append(chunk.audio_int16_bytes)
    return _resample_pcm16(b"".join(chunks), src, rate)


def speak_pcm(text: str, voice: str = "", rate: int = RATE) -> bytes:
    """16-bit mono PCM of `text` in a local voice. Empty when nothing to say."""
    words = " ".join((text or "").split())
    if not words:
        return b""
    if _URDU.search(words):
        pcm = speak_urdu_pcm(words, rate)
        if pcm:
            return pcm
    if not available():
        return b""
    chosen = voice or default_voice()
    with tempfile.TemporaryDirectory(prefix="freefall-tts-") as folder:
        wav = Path(folder) / "line.wav"
        cmd = [
            "say", "-o", str(wav),
            "--file-format=WAVE", f"--data-format=LEI16@{rate}",
            words[:400],
        ]
        if chosen:
            cmd[1:1] = ["-v", chosen]
        subprocess.check_call(cmd, timeout=20)
        with wave.open(str(wav), "rb") as w:
            return w.readframes(w.getnframes())


async def speak_pcm_async(text: str, voice: str = "", rate: int = RATE) -> bytes:
    return await asyncio.to_thread(speak_pcm, text, voice, rate)
