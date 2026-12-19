import asyncio
import io
import wave

from freefall.audio.sources import wav_chunks


def _wav_bytes(pcm: bytes, rate: int) -> bytes:
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(pcm)
    return buf.getvalue()


def test_realtime_pacing_does_not_drift(tmp_path):
    rate = 8000
    # 20 chunks of 30 ms. The consumer is slower than its slot on every chunk,
    # so "sleep 30 ms per chunk" pacing falls behind the audio clock by the
    # summed overshoot (~120 ms here) instead of holding the 30 ms grid.
    pcm = b"\x00\x20" * (rate * 30 // 1000 * 20)
    path = tmp_path / "tone.wav"
    path.write_bytes(_wav_bytes(pcm, rate))
    gaps: list[float] = []

    async def run():
        loop = asyncio.get_running_loop()
        start = loop.time()
        last = start
        async for _ in wav_chunks(path, realtime=True, chunk_ms=30):
            now = loop.time()
            gaps.append(now - last)
            last = now
            await asyncio.sleep(0.005)  # consumer work inside its slot
        return loop.time() - start

    elapsed = asyncio.run(run())
    assert 0.55 < elapsed < 0.68, elapsed  # ~0.60s; naive pacing lands ~0.72s+
    assert all(gap >= 0.02 for gap in gaps), gaps  # paced, not instant
