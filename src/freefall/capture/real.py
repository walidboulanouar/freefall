"""Is this frame a real picture of a screen, and may a click use it?

A click's X and Y mean something only on a picture of the screen. A frame of
one flat colour is not one: the app sends plain gray frames when it captures
nothing (its self-test and first look), and a display that is asleep or may
not be recorded can come back all black.
"""

from __future__ import annotations

from ..commands import Command
from ..types import Frame

# JPEG keeps a flat colour flat; allow a little rounding.
FLAT_SPREAD = 6
NO_CAPTURE = "no_screen_capture"


def is_blank(img) -> bool:
    """True when every pixel of a Pillow image is (nearly) the same colour."""
    bands = img.getextrema()
    if bands and not isinstance(bands[0], tuple):
        bands = (bands,)
    return all(high - low <= FLAT_SPREAD for low, high in bands)


def clicks(cmd: Command) -> bool:
    """Lines that press a mouse button at a place read off the screenshot.
    Letting go of a button is never one: it must always be possible."""
    return cmd.verb in {"click", "double", "drag"} or (cmd.verb == "hold" and cmd.args.get("key") == "mouse")


def capture_refusal(cmd: Command, frame: Frame | None) -> str | None:
    """Why `cmd` may not press the mouse on `frame`, or None when it may."""
    if not clicks(cmd):
        return None
    if frame is None:
        why = "there is no picture of the screen"
    elif frame.meta.get("blank"):
        why = "the picture of the screen is blank"
    else:
        return None
    return f"{NO_CAPTURE}: nothing was clicked, because {why}"
