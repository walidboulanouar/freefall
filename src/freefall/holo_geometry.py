"""Read-only normalized grounding for an exact, immutable screenshot.

This is for scoring already-captured images. It never captures a desktop,
looks up a window, calls a model, or moves the pointer.
"""

import hashlib
import json
from io import BytesIO

from PIL import Image

from .commands import normalized_point


def _unique_fields(pairs):
    out = {}
    for key, value in pairs:
        if key in out:
            raise ValueError("duplicate grounding coordinate")
        out[key] = value
    return out


def parse_normalized_reply(reply: str) -> tuple[int, int]:
    """H Company's documented one-object output; reject ambiguity and prose."""
    if not isinstance(reply, str) or len(reply) > 160:
        raise ValueError("grounding reply must be a single small x/y object")
    data = json.loads(reply, object_pairs_hook=_unique_fields)
    if type(data) is not dict or set(data) != {"x", "y"}:
        raise ValueError("grounding reply must contain exactly x and y")
    x, y = data["x"], data["y"]
    normalized_point(x, y, 1, 1)  # validate the coordinates with the production converter
    return x, y


def score_normalized_reply(
    reply: str, *, image: bytes, expected_sha256: str, width: int, height: int, bounds: tuple[int, int, int, int]
) -> tuple[tuple[int, int], bool]:
    """Scale and hit-test against pre-recorded AX bounds from the same crop.

    `width` and `height` are the exact image's decoded dimensions; bounds
    are half-open x0,y0,x1,y1 pixels on that image, not macOS desktop points.
    The caller pins the expected hash before model inference. An image/hash
    mismatch is a rejected result, never a miss or hit.
    """
    if type(image) is not bytes or not 0 < len(image) <= 16 * 1024 * 1024:
        raise ValueError("invalid screenshot bytes")
    if hashlib.sha256(image).hexdigest() != expected_sha256:
        raise ValueError("stale screenshot: exact image does not match the frozen reference")
    if any(type(d) is not int or not 0 < d <= 4096 for d in (width, height)):
        raise ValueError("invalid screenshot dimensions")
    with Image.open(BytesIO(image), formats=("JPEG", "PNG")) as decoded:
        if (
            decoded.size != (width, height)
            or decoded.getexif().get(274, 1) != 1
            or getattr(decoded, "n_frames", 1) != 1
        ):
            raise ValueError("screenshot dimensions, orientation, or frame count changed")
        decoded.load()
    if len(bounds) != 4 or any(type(n) is not int for n in bounds):
        raise ValueError("invalid control bounds")
    x0, y0, x1, y1 = bounds
    if not (0 <= x0 < x1 <= width and 0 <= y0 < y1 <= height):
        raise ValueError("control bounds are outside the screenshot")
    x, y = normalized_point(*parse_normalized_reply(reply), width, height)
    return (x, y), x0 <= x < x1 and y0 <= y < y1
