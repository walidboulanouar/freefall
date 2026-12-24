"""Find a recorded picture of a control in a frame, or say it is not there.

The search is normalised cross-correlation at half size, then a check at full
size. Correlation alone is not enough to click on: it ignores contrast, so a
greyed-out button matches its live twin, and it averages, so "Post" matches
"Past". The full-size check therefore compares raw pixels in small tiles and
takes the worst one. Moving a window shifts its text by part of a pixel once
the Retina picture is scaled down, so the check also tries quarter-pixel shifts
of the picture, on lightly blurred pixels. Two places that both pass mean "not
known", never a pick.
"""

from __future__ import annotations

from dataclasses import dataclass

COARSE = 2  # search at 1/COARSE size
COARSE_MIN = 0.62  # correlation worth a full-size look
TILE = 6  # px, full size
MAX_TILE = 20.0  # worst tile, 0..255. Replay screens: right places <= 18.2, wrong or greyed >= 22.5
MAX_MEAN = 7.0  # whole patch
ROUGH_MEAN = 22.0  # half-size check before the full one
SHIFTS = tuple((i / 4, j / 4) for i in range(4) for j in range(4))
MAX_CANDIDATES = 12


class MatchUnavailable(RuntimeError):
    """numpy is not installed: the fast path is off, nothing else changes."""


def _np():
    try:
        import numpy
    except ImportError as exc:
        raise MatchUnavailable("the fast path needs numpy (it ships in the Freefall app's brain)") from exc
    return numpy


@dataclass(frozen=True)
class Hit:
    x: int  # top left of the patch in the frame
    y: int
    mean: float
    worst: float


def pixels(img):
    """An RGB Pillow image as a float array."""
    np = _np()
    return np.asarray(img.convert("RGB"), dtype=np.float32)


def _blur(a):
    np = _np()
    p = np.pad(a, ((1, 1), (1, 1), (0, 0)), "edge")
    rows = (p[:-2] + 2 * p[1:-1] + p[2:]) / 4
    return (rows[:, :-2] + 2 * rows[:, 1:-1] + rows[:, 2:]) / 4


def _shift(a, fx: float, fy: float):
    """`a` moved right and down by part of a pixel, one row and column smaller."""
    a = a[:, 1:] * (1 - fx) + a[:, :-1] * fx
    return a[1:] * (1 - fy) + a[:-1] * fy


def _half(a):
    h, w = a.shape[0] // COARSE * COARSE, a.shape[1] // COARSE * COARSE
    return a[:h, :w].reshape(h // COARSE, COARSE, w // COARSE, COARSE).mean((1, 3))


class Scene:
    """One frame, prepared once and searched for many patches."""

    def __init__(self, img):
        np = _np()
        self.rgb = pixels(img)
        self.soft = _blur(self.rgb)
        self.gray = _half(self.soft.mean(2))
        self.shape = self.gray.shape
        self.spectrum = np.fft.rfft2(self.gray - self.gray.mean())
        self.zero = self.gray - self.gray.mean()
        # Summed-area tables: the mean and energy under every patch position.
        pad = ((1, 0), (1, 0))
        self.sum1 = np.pad(self.zero.astype(np.float64), pad).cumsum(0).cumsum(1)
        self.sum2 = np.pad(self.zero.astype(np.float64) ** 2, pad).cumsum(0).cumsum(1)

    def _box(self, table, h, w):
        return table[h:, w:] - table[:-h, w:] - table[h:, :-w] + table[:-h, :-w]

    def correlate(self, patch):
        np = _np()
        t = _half(_blur(patch).mean(2))
        h, w = t.shape
        if h > self.shape[0] or w > self.shape[1] or min(h, w) < 3:
            return None
        t = t - t.mean()
        energy = float((t * t).sum())
        if energy < 1e-3 * t.size:
            return None  # a flat patch is everywhere
        num = np.fft.irfft2(self.spectrum * np.conj(np.fft.rfft2(t, self.shape)), self.shape)
        num = num[: self.shape[0] - h + 1, : self.shape[1] - w + 1]
        var = self._box(self.sum2, h, w) - self._box(self.sum1, h, w) ** 2 / t.size
        return num / np.sqrt(np.maximum(var, 1.0) * energy)

    def compare(self, shifted, x: int, y: int) -> tuple[float, float]:
        """(mean, worst tile) difference with one shifted patch laid at x, y."""
        np = _np()
        h, w = shifted.shape[:2]
        spot = self.soft[y + 1 : y + 1 + h, x + 1 : x + 1 + w]
        if x < 0 or y < 0 or spot.shape != shifted.shape:
            return 255.0, 255.0
        d = np.abs(spot - shifted).mean(2)
        ys, xs = np.arange(0, max(1, h - TILE // 2), TILE), np.arange(0, max(1, w - TILE // 2), TILE)
        sums = np.add.reduceat(np.add.reduceat(d, ys, 0), xs, 1)
        area = np.diff(np.append(ys, h))[:, None] * np.diff(np.append(xs, w))[None, :]
        return float(d.mean()), float((sums / area).max())

    def settle(self, variants, x: int, y: int) -> Hit:
        """The best full-size fit near x, y: whole pixels first, then parts."""
        near = min((self.compare(variants[0], i, j)[0], i, j) for i in range(x - 2, x + 3) for j in range(y - 2, y + 3))
        if near[0] > 4 * MAX_MEAN:
            return Hit(x, y, 255.0, 255.0)
        fits = (
            Hit(i, j, *self.compare(v, i, j))
            for v in variants
            for i in range(near[1] - 1, near[1] + 2)
            for j in range(near[2] - 1, near[2] + 2)
        )
        return min(fits, key=lambda hit: hit.worst)

    def find(self, patch, max_tile: float = MAX_TILE, max_mean: float = MAX_MEAN) -> list[Hit]:
        """Every place that shows the patch, best first. Empty: not on screen."""
        np = _np()
        score = self.correlate(patch)
        if score is None:
            return []
        score = score.copy()
        h, w = patch.shape[0] // COARSE, patch.shape[1] // COARSE
        soft = _blur(patch)
        rough = _half(soft.mean(2))
        variants = [_shift(soft, *s) for s in SHIFTS]
        hits = []
        for _ in range(MAX_CANDIDATES):
            j, i = np.unravel_index(int(score.argmax()), score.shape)
            if score[j, i] < COARSE_MIN:
                break
            # Raw pixels at half size first: most peaks are other words in the
            # same style, and this rules them out for a fraction of the cost.
            spot = self.gray[j : j + rough.shape[0], i : i + rough.shape[1]]
            if float(np.abs(spot - rough).mean()) > ROUGH_MEAN:
                score[max(0, j - h // 2) : j + h // 2 + 1, max(0, i - w // 2) : i + w // 2 + 1] = -1
                continue
            best = self.settle(variants, i * COARSE, j * COARSE)
            if best.mean <= max_mean and best.worst <= max_tile:
                hits.append(best)
            # Clear this peak. A second copy at least half a patch away stays.
            score[max(0, j - h // 2) : j + h // 2 + 1, max(0, i - w // 2) : i + w // 2 + 1] = -1
        return sorted(hits, key=lambda hit: hit.mean)

    def only(self, patch, **limits) -> Hit | None:
        """The one place that shows the patch. None when absent or ambiguous."""
        hits = self.find(patch, **limits)
        return hits[0] if len(hits) == 1 else None
