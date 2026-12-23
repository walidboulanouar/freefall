"""Offline macOS push-to-talk benchmark. Synthetic WAVs only, no app actions."""
import asyncio
import re
import statistics
import subprocess
import sys
import tempfile
import time
import wave
from pathlib import Path

from freefall.audio.local_speech import LocalTranscription

PHRASES = (
    "Open the calculator",
    "Open Chrome, go to YouTube, and type Happy Birthday",
    "Scroll down",
    "Open Safari",
    "Type hello world",
    "Open Notes",
)


def normalized(text):
    return re.findall(r"[a-z]+", text.lower().replace("you tube", "youtube"))


async def run(folder):
    model = LocalTranscription("canary:180m-flash", "en")
    for i in [0, *range(len(PHRASES)), *range(len(PHRASES))]:
        with wave.open(str(folder / f"{i}.wav")) as f:
            assert (f.getframerate(), f.getnchannels(), f.getsampwidth()) == (24000, 1, 2)
            pcm = f.readframes(f.getnframes())
            assert pcm
        start = time.perf_counter()
        heard = await model.transcribe(pcm, 24000)
        print(i, round((time.perf_counter() - start) * 1000), int(normalized(heard) == normalized(PHRASES[i])), heard)


def benchmark():
    times = {"cold": [], "warm": [], "compound": []}
    hits = 0
    with tempfile.TemporaryDirectory() as folder:
        for i, text in enumerate(PHRASES):
            subprocess.run(["say", "-v", "Samantha", "-o", f"{folder}/{i}.wav", "--file-format=WAVE",
                            "--data-format=LEI16@24000", text], check=True)
        for _ in range(3):
            rows = subprocess.check_output([sys.executable, "-B", __file__, folder], text=True).splitlines()
            assert len(rows) == 1 + 2 * len(PHRASES)
            for j, row in enumerate(rows):
                i, ms, hit, *_ = row.split()
                times["cold" if not j else "compound" if i == "1" else "warm"].append(int(ms))
                hits += int(hit)
                if not j or hit == "0" or i == "1":
                    print(row)
    print("Normalized matches", hits, "/", sum(map(len, times.values())))
    for kind, values in times.items():
        print(kind, len(values), "p50 ms", statistics.median(values), "range", min(values), max(values))


if __name__ == "__main__":
    if len(sys.argv) == 1:
        benchmark()
    else:
        asyncio.run(run(Path(sys.argv[1])))
