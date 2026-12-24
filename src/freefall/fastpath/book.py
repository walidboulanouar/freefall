"""The book of known controls: a reviewed JSON file of small pictures.

A book holds pictures of screen parts, so where they came from matters. Only
a book that says it was made from a synthetic, patient-free source loads, and
the tool that writes books (training/fastpath) accepts no other source. That
is a declaration the reviewer checks, not something code can prove.
"""

from __future__ import annotations

import base64
import io
import json
import re
from dataclasses import dataclass, field
from pathlib import Path

from .match import Scene, pixels

FORMAT = "freefall-control-book/1"
MAX_BYTES = 8_000_000
MAX_CONTROLS = 500
MAX_SIDE = 320  # px: a control and a little around it, never a whole screen

_LEAD = re.compile(r"^(?:please )?(double[- ]click|click|press|tap|choose|select|open|toggle)(?: on)?\s+(.*)$", re.I)
_END = re.compile(r"\s+(?:button|icon|tab|checkbox|check box|item in the sidebar|sidebar item|link)$", re.I)


class BookError(ValueError):
    """A book this build will not use, with the reason."""


def instruction(text: str) -> tuple[str, str] | None:
    """`Click the Save button.` -> ("click", "the Save button"). None: not one click."""
    m = _LEAD.match(" ".join(text.split()).rstrip("."))
    if not m or not m[2].strip():
        return None
    return ("double" if m[1].lower().startswith("double") else "click"), m[2].strip()


def key(target: str) -> str:
    """How a control's name is compared: exactly, but for case, `the` and the kind word."""
    name = " ".join(target.split()).strip("\"'").casefold()
    return _END.sub("", name.removeprefix("the ")).strip("\"' ")


@dataclass(frozen=True)
class Control:
    name: str
    patch: object  # RGB array
    dx: int  # where to click, from the patch's top left
    dy: int


@dataclass
class Screen:
    app: str
    size: tuple[int, int]  # the frame size its pictures were taken at
    landmark: object
    controls: dict[str, Control] = field(default_factory=dict)


@dataclass(frozen=True)
class Found:
    x: int
    y: int
    control: Control


def _image(data) -> object:
    from PIL import Image

    try:
        im = Image.open(io.BytesIO(base64.b64decode(data, validate=True)))
        if im.format != "PNG" or max(im.size) > MAX_SIDE:
            raise ValueError(f"needs a PNG of at most {MAX_SIDE} px a side")
        return pixels(im)
    except (ValueError, TypeError, OSError) as exc:
        raise BookError(f"bad picture: {exc}") from None


class Book:
    def __init__(self, screens: list[Screen]):
        self.screens = screens

    @classmethod
    def load(cls, path: str | Path) -> "Book":
        p = Path(path).expanduser()
        try:
            if p.stat().st_size > MAX_BYTES:
                raise BookError(f"{p.name} is larger than {MAX_BYTES // 1_000_000} MB")
            data = json.loads(p.read_text())
        except (OSError, ValueError) as exc:
            if isinstance(exc, BookError):
                raise
            raise BookError(f"cannot read the control book {p.name}: {type(exc).__name__}") from None
        return cls.read(data)

    @classmethod
    def read(cls, data) -> "Book":
        if not isinstance(data, dict) or data.get("format") != FORMAT:
            raise BookError(f"not a {FORMAT} file")
        source = data.get("source")
        if (
            not isinstance(source, dict)
            or source.get("synthetic") is not True
            or source.get("patient_free") is not True
        ):
            raise BookError("the book does not say it came from a synthetic, patient-free source")
        screens, count = [], 0
        for s in data.get("screens") or []:
            try:
                w, h = (int(v) for v in s["size"])
                screen = Screen(str(s["app"]), (w, h), _image(s["landmark"]))
                for c in s["controls"]:
                    patch, dx, dy = _image(c["patch"]), int(c["at"][0]), int(c["at"][1])
                    if not (0 <= dx < patch.shape[1] and 0 <= dy < patch.shape[0]):
                        raise BookError(f"{c['name']!r}: the click point is outside its picture")
                    k = key(str(c["name"]))
                    if not k or k in screen.controls:
                        raise BookError(f"{c['name']!r}: empty or repeated name on one screen")
                    screen.controls[k] = Control(str(c["name"]), patch, dx, dy)
                    count += 1
            except (KeyError, TypeError, ValueError, IndexError) as exc:
                if isinstance(exc, BookError):
                    raise
                raise BookError(f"a screen in the book is malformed: {type(exc).__name__}") from None
            screens.append(screen)
        if not count or count > MAX_CONTROLS:
            raise BookError(f"a book holds 1-{MAX_CONTROLS} controls (this one has {count})")
        return cls(screens)

    def find(self, scene: Scene, target: str) -> Found | None:
        """The one place `target` is on this frame, or None: unknown name,
        another screen or size, not visible, greyed out, or more than one."""
        k = key(target)
        size = (scene.rgb.shape[1], scene.rgb.shape[0])
        found = []
        for s in self.screens:
            c = s.controls.get(k)
            if c is None or s.size != size or scene.only(s.landmark) is None:
                continue
            if (hit := scene.only(c.patch)) is not None:
                found.append(Found(hit.x + c.dx, hit.y + c.dy, c))
        return found[0] if len(found) == 1 else None
