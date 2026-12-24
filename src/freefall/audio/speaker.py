"""Speaker check: is this the enrolled owner, not someone else in the room?

When the CAM++ speaker model is installed, each clip becomes a 192-d
voiceprint. Otherwise a lighter mel/pitch print is used. Enrollment averages
a few prints from the same microphone. Prints stay on this Mac.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
from pathlib import Path

RATE = 16_000
FRAME = 400  # 25 ms
HOP = 160  # 10 ms
MELS = 20
MATCH = 0.93
CAM_MATCH = 0.75
PITCH_SLACK = 0.16
MIN_S = 0.35
CAM_SHA256 = "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b"
CAM_URL = (
    "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/main/"
    "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx"
)
_CAM_SESSION = None


def _samples(pcm: bytes) -> list[float]:
    n = len(pcm) // 2
    out = [0.0] * n
    for i in range(n):
        out[i] = int.from_bytes(pcm[i * 2 : i * 2 + 2], "little", signed=True) / 32768.0
    return out


def resample_pcm16(pcm: bytes, src: int, dst: int = RATE) -> bytes:
    if src == dst or not pcm:
        return pcm
    src_s = _samples(pcm)
    if not src_s:
        return b""
    n = max(1, int(len(src_s) * dst / src))
    out = bytearray()
    for i in range(n):
        x = i * (len(src_s) - 1) / max(1, n - 1)
        j = int(x)
        f = x - j
        a = src_s[j]
        b = src_s[min(j + 1, len(src_s) - 1)]
        v = int(max(-1.0, min(1.0, a + (b - a) * f)) * 32767)
        out += int(v).to_bytes(2, "little", signed=True)
    return bytes(out)


def _hz_to_mel(hz: float) -> float:
    return 2595.0 * math.log10(1.0 + hz / 700.0)


def _mel_to_hz(mel: float) -> float:
    return 700.0 * (10 ** (mel / 2595.0) - 1.0)


def _fft(frame: list[float]) -> list[float]:
    """Power spectrum via a radix-2 FFT. Frame length is padded to 512."""
    n = 512
    re = frame[:n] + [0.0] * max(0, n - len(frame))
    im = [0.0] * n
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j ^= bit
        if i < j:
            re[i], re[j] = re[j], re[i]
            im[i], im[j] = im[j], im[i]
    length = 2
    while length <= n:
        ang = -2.0 * math.pi / length
        wlen_re, wlen_im = math.cos(ang), math.sin(ang)
        for start in range(0, n, length):
            wr, wi = 1.0, 0.0
            half = length // 2
            for k in range(half):
                ur, ui = re[start + k], im[start + k]
                vr = re[start + k + half] * wr - im[start + k + half] * wi
                vi = re[start + k + half] * wi + im[start + k + half] * wr
                re[start + k], im[start + k] = ur + vr, ui + vi
                re[start + k + half], im[start + k + half] = ur - vr, ui - vi
                wr, wi = wr * wlen_re - wi * wlen_im, wr * wlen_im + wi * wlen_re
        length *= 2
    return [re[i] * re[i] + im[i] * im[i] for i in range(n // 2 + 1)]


def _mel_bank() -> list[list[float]]:
    nfft = 257
    low, high = _hz_to_mel(80.0), _hz_to_mel(RATE / 2)
    points = [_mel_to_hz(low + (high - low) * i / (MELS + 1)) for i in range(MELS + 2)]
    bins = [min(nfft - 1, int((RATE and (p * 512 / RATE)))) for p in points]
    bank = []
    for m in range(1, MELS + 1):
        row = [0.0] * nfft
        left, centre, right = bins[m - 1], bins[m], bins[m + 1]
        for k in range(left, centre):
            if centre != left:
                row[k] = (k - left) / (centre - left)
        for k in range(centre, right):
            if right != centre:
                row[k] = (right - k) / (right - centre)
        bank.append(row)
    return bank


_BANK = _mel_bank()


def _pitch(frame: list[float]) -> float:
    """Autocorrelation pitch in Hz, or 0 when the frame is not voiced."""
    best_lag, best = 0, 0.0
    energy = sum(x * x for x in frame) or 1e-9
    min_lag, max_lag = RATE // 400, RATE // 70
    for lag in range(min_lag, min(max_lag, len(frame) - 1)):
        corr = sum(frame[i] * frame[i + lag] for i in range(0, len(frame) - lag, 2))
        if corr > best:
            best, best_lag = corr, lag
    if best_lag == 0 or best / energy < 0.3:
        return 0.0
    return RATE / best_lag


def cam_model_path() -> Path:
    override = os.environ.get("FREEFALL_SPEAKER_MODEL")
    if override == "off":
        return Path("/nonexistent/speaker.onnx")
    if override:
        return Path(override)
    return Path.home() / "Library/Application Support/Freefall/models/speaker-campplus/campplus.onnx"


def cam_ready() -> bool:
    path = cam_model_path()
    return path.is_file() and path.stat().st_size > 1_000_000


def ensure_cam_model() -> Path | None:
    """Download the speaker model once, checked by SHA-256. None if it cannot."""
    path = cam_model_path()
    if cam_ready():
        return path
    if os.environ.get("FREEFALL_SPEAKER_MODEL") == "off":
        return None
    try:
        import httpx
    except ImportError:
        return None
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".part")
    try:
        with httpx.stream("GET", CAM_URL, follow_redirects=True, timeout=60.0) as r:
            r.raise_for_status()
            h = hashlib.sha256()
            with tmp.open("wb") as fh:
                for chunk in r.iter_bytes(1 << 20):
                    h.update(chunk)
                    fh.write(chunk)
        if h.hexdigest() != CAM_SHA256:
            tmp.unlink(missing_ok=True)
            return None
        tmp.replace(path)
        return path
    except Exception:
        tmp.unlink(missing_ok=True)
        return None


def _cam_session():
    global _CAM_SESSION
    if _CAM_SESSION is not None:
        return _CAM_SESSION
    if not cam_ready():
        return None
    try:
        import onnxruntime as ort
    except ImportError:
        return None
    _CAM_SESSION = ort.InferenceSession(str(cam_model_path()), providers=["CPUExecutionProvider"])
    return _CAM_SESSION


def _fbank80(samples: list[float]):
    import numpy as np

    x = np.asarray(samples, dtype=np.float32) * 32768.0
    if x.size < FRAME:
        return None
    x = np.append(x[0], x[1:] - 0.97 * x[:-1])
    n = 1 + max(0, (len(x) - FRAME) // HOP)
    frames = np.lib.stride_tricks.as_strided(
        x, shape=(n, FRAME), strides=(x.strides[0] * HOP, x.strides[0])
    ).copy()
    frames *= np.hamming(FRAME).astype(np.float32)
    spec = np.abs(np.fft.rfft(frames, n=512)) ** 2

    def hz_to_mel(hz):
        return 2595.0 * np.log10(1.0 + hz / 700.0)

    def mel_to_hz(mel):
        return 700.0 * (10 ** (mel / 2595.0) - 1.0)

    points = mel_to_hz(np.linspace(hz_to_mel(20.0), hz_to_mel(RATE / 2), 82))
    bins = np.floor(513 * points / RATE).astype(int)
    fb = np.zeros((80, spec.shape[1]), dtype=np.float32)
    for m in range(1, 81):
        left, centre, right = bins[m - 1], bins[m], bins[m + 1]
        for k in range(left, centre):
            if centre != left:
                fb[m - 1, k] = (k - left) / (centre - left)
        for k in range(centre, right):
            if right != centre:
                fb[m - 1, k] = (right - k) / (right - centre)
    feat = np.log(np.maximum(spec @ fb.T, 1e-10)).astype(np.float32)
    feat -= feat.mean(axis=0, keepdims=True)
    return feat


def _cam_embed(pcm: bytes, rate: int) -> list[float] | None:
    session = _cam_session()
    if session is None:
        return None
    pcm = resample_pcm16(pcm, rate, RATE)
    samples = _samples(pcm)
    if len(samples) < int(RATE * MIN_S):
        return None
    feat = _fbank80(samples)
    if feat is None or feat.shape[0] < 8:
        return None
    vec = session.run(None, {"x": feat[None, ...]})[0][0]
    norm = math.sqrt(sum(float(v) * float(v) for v in vec)) or 1.0
    return [float(v) / norm for v in vec]


def embed(pcm: bytes, rate: int = RATE) -> list[float] | None:
    """Voiceprint for one clip, or None when it is too short or silent."""
    cam = _cam_embed(pcm, rate)
    if cam is not None:
        return cam
    pcm = resample_pcm16(pcm, rate, RATE)
    samples = _samples(pcm)
    if len(samples) < int(RATE * MIN_S):
        return None
    # Pre-emphasis and a light DC cut.
    prev = 0.0
    for i, x in enumerate(samples):
        samples[i] = x - 0.97 * prev
        prev = x
    window = [0.54 - 0.46 * math.cos(2 * math.pi * i / (FRAME - 1)) for i in range(FRAME)]
    mel_sum = [0.0] * MELS
    mel_sq = [0.0] * MELS
    pitches: list[float] = []
    centroids: list[float] = []
    frames = 0
    for start in range(0, len(samples) - FRAME, HOP):
        frame = [samples[start + i] * window[i] for i in range(FRAME)]
        if sum(x * x for x in frame) / FRAME < 1e-5:
            continue
        spec = _fft(frame)
        mels = []
        for row in _BANK:
            e = sum(row[k] * spec[k] for k in range(len(spec)))
            mels.append(math.log(e + 1e-9))
        for i, v in enumerate(mels):
            mel_sum[i] += v
            mel_sq[i] += v * v
        mag = [math.sqrt(v) for v in spec]
        total = sum(mag) or 1e-9
        centroids.append(sum(i * mag[i] for i in range(len(mag))) / total)
        p = _pitch(frame)
        if p:
            pitches.append(p)
        frames += 1
    if frames < 8:
        return None
    vec = []
    for i in range(MELS):
        mean = mel_sum[i] / frames
        var = max(0.0, mel_sq[i] / frames - mean * mean)
        vec.extend((mean, math.sqrt(var)))
    hist = [0.0] * 8
    if pitches:
        pm = sum(pitches) / len(pitches)
        pv = math.sqrt(sum((p - pm) ** 2 for p in pitches) / len(pitches))
        for p in pitches:
            hist[min(7, max(0, int((p - 70) / 30)))] += 1.0
        total_p = sum(hist) or 1.0
        hist = [h / total_p for h in hist]
        # Pitch is weighted up so two people with similar vowels still separate.
        vec.extend((pm / 120.0, pv / 40.0, len(pitches) / frames, *hist))
    else:
        vec.extend((0.0, 0.0, 0.0, *hist))
    cm = sum(centroids) / len(centroids)
    vec.append(cm / 80.0)
    # L2 normalize so cosine is a plain dot product.
    norm = math.sqrt(sum(v * v for v in vec)) or 1.0
    return [v / norm for v in vec]


def pitch_mean(pcm: bytes, rate: int = RATE) -> float:
    vec = embed(pcm, rate)
    if not vec:
        return 0.0
    # After L2 norm the raw Hz is gone; recompute from the clip.
    pcm = resample_pcm16(pcm, rate, RATE)
    samples = _samples(pcm)
    prev = 0.0
    for i, x in enumerate(samples):
        samples[i] = x - 0.97 * prev
        prev = x
    window = [0.54 - 0.46 * math.cos(2 * math.pi * i / (FRAME - 1)) for i in range(FRAME)]
    pitches = []
    for start in range(0, len(samples) - FRAME, HOP):
        frame = [samples[start + i] * window[i] for i in range(FRAME)]
        p = _pitch(frame)
        if p:
            pitches.append(p)
    return sum(pitches) / len(pitches) if pitches else 0.0


def similarity(a: list[float], b: list[float]) -> float:
    n = min(len(a), len(b))
    return sum(a[i] * b[i] for i in range(n))


def average(prints: list[list[float]]) -> list[float] | None:
    if not prints:
        return None
    n = len(prints[0])
    acc = [0.0] * n
    for p in prints:
        for i in range(n):
            acc[i] += p[i]
    norm = math.sqrt(sum(v * v for v in acc)) or 1.0
    return [v / norm for v in acc]


class SpeakerBook:
    """Enrolled owner print, stored as numbers only."""

    def __init__(self, path: Path, threshold: float | None = None):
        self.path = path
        self.threshold = CAM_MATCH if threshold is None and cam_ready() else (MATCH if threshold is None else threshold)
        self.print: list[float] | None = None
        self.pitch = 0.0
        self.load()

    @property
    def enrolled(self) -> bool:
        return self.print is not None

    def load(self) -> None:
        try:
            data = json.loads(self.path.read_text())
        except (OSError, ValueError):
            self.print = None
            self.pitch = 0.0
            return
        vec = data.get("print")
        self.print = [float(x) for x in vec] if isinstance(vec, list) and vec else None
        self.pitch = float(data.get("pitch") or 0.0)

    def save(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.path.write_text(json.dumps({"print": self.print or [], "pitch": self.pitch}))
        try:
            self.path.chmod(0o600)
        except OSError:
            pass

    def enroll(self, clips: list[tuple[bytes, int]]) -> bool:
        prints = [p for pcm, rate in clips if (p := embed(pcm, rate))]
        pitches = [pitch_mean(pcm, rate) for pcm, rate in clips]
        pitches = [p for p in pitches if p]
        if len(prints) < 2:
            return False
        # The enrollment clips must sound like the same person.
        base = prints[0]
        if any(similarity(base, p) < self.threshold - 0.04 for p in prints[1:]):
            return False
        self.print = average(prints)
        self.pitch = sum(pitches) / len(pitches) if pitches else 0.0
        self.save()
        return self.print is not None

    def forget(self) -> None:
        self.print = None
        self.pitch = 0.0
        try:
            self.path.unlink()
        except OSError:
            pass

    def matches(self, pcm: bytes, rate: int) -> tuple[bool, float]:
        if self.print is None:
            return False, 0.0
        got = embed(pcm, rate)
        if got is None:
            return False, 0.0
        score = similarity(self.print, got)
        if score < self.threshold:
            return False, score
        if not cam_ready():
            heard = pitch_mean(pcm, rate)
            if self.pitch and heard and abs(heard - self.pitch) / self.pitch > PITCH_SLACK:
                return False, score
        return True, score
