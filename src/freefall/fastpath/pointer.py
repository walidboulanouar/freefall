"""The fast pointer: `point "Click the Save button"` without waiting for the planner's eyes.

    1. the control book: a picture match in code, no model
    2. a small local model, believed only when a second look at an enlarged
       crop around its answer lands on the same spot
    3. the large local model, held to the same second look
    4. otherwise it says it is not sure and clicks nothing

It only ever returns lines to `dispatch`, so the safety gate, the confirmation,
the window checks and the stop key stand between it and the screen exactly as
they do for the planner. A sent click is never sent again: repeating one that
did land could submit twice. A click that changed nothing is reported as that.
"""

from __future__ import annotations

import io
import re
import time
from collections.abc import Awaitable, Callable
from contextlib import aclosing
from dataclasses import dataclass, field, replace

from ..commands import NORM1000, coordinate_space, normalized_point
from ..point.dexter import PointerError, PointResult
from ..providers.base import Message
from ..types import Frame
from .book import Book, Found, instruction
from .match import MatchUnavailable, Scene

# Reading the picture is most of a model's time and grows faster than its area,
# so the first look is at a small copy and only the crop is seen in full.
FIRST_EDGE = 768  # px, the first look's long edge
ZOOM = 3  # the second look: 1/ZOOM of the frame each way, enlarged
AGREE_PX = 14  # how far apart two looks may land and still be one spot
STILL = 6.0  # mean difference around the point that still counts as unchanged
CHANGE_TIMEOUT_S = 2.5  # longer than the capture heartbeat (2 s), see visible_change
CHANGED_TILE = 12.0  # mean difference in one 16 px tile that counts as a visible change
ABSENT = "NOT_VISIBLE"
_SYSTEM = "You find controls in screenshots. Reply with the JSON object or the one word asked for, nothing else."
_ASK = (
    "Localize an element on the GUI image according to the provided target and output a click position.\n"
    'Reply with only {{"x": int, "y": int}}: the center of the element, normalized to 0-1000, top left is 0,0. '
    f"If the target is not visible, or is greyed out, reply only {ABSENT}.\nTarget: {{target}}"
)


@dataclass
class Look:
    """One answer from a model: a frame pixel, or None for not visible."""

    point: tuple[int, int] | None
    first_ms: float = 0.0  # to the first token: upload, picture and prompt
    rest_ms: float = 0.0  # writing the answer
    reply: str = ""


@dataclass
class Ground:
    point: tuple[int, int] | None
    tier: str = "none"  # book | small | large | none
    looks: list[tuple[str, Look]] = field(default_factory=list)
    book_ms: float = 0.0
    why: str = ""


def picture(frame: Frame):
    from PIL import Image

    with Image.open(io.BytesIO(frame.jpeg)) as im:
        return im.convert("RGB")


def visible_change(a: Frame, b: Frame) -> bool:
    """Whether any part of the screen looks different. The capture's own change
    gate compares small thumbnails, so a ticked box or a new status word passes
    under it and arrives only as a heartbeat frame marked unchanged."""
    from PIL import Image, ImageChops

    if (a.width, a.height) != (b.width, b.height):
        return True
    diff = ImageChops.difference(picture(a).convert("L"), picture(b).convert("L"))
    tiles = diff.resize((max(1, a.width // 16), max(1, a.height // 16)), Image.Resampling.BOX)
    return tiles.getextrema()[1] >= CHANGED_TILE


def shrunk(frame: Frame, edge: int) -> Frame:
    from ..capture.gate import downscale, encode_jpeg, fit_size

    w, h = fit_size(frame.width, frame.height, edge)
    if (w, h) == (frame.width, frame.height):
        return frame
    return replace(frame, jpeg=encode_jpeg(downscale(picture(frame), edge), 85), width=w, height=h)


def read_point(text: str) -> tuple[int, int] | None:
    """The one point in a reply, 0-1000. Small models often break the JSON
    (`{"x": 833, 309}`) around two good numbers. Exactly two whole numbers in
    range are a point; anything else is no answer. A second look checks it."""
    if ABSENT in text or re.search(r"[-.]\s*\d", text):
        return None
    numbers = [int(n) for n in re.findall(r"\d+", text)]
    return (numbers[0], numbers[1]) if len(numbers) == 2 and max(numbers) <= 1000 else None


def crop_box(frame: Frame, at: tuple[int, int]) -> tuple[int, int, int, int]:
    w, h = frame.width // ZOOM, frame.height // ZOOM
    x = min(max(at[0] - w // 2, 0), frame.width - w)
    y = min(max(at[1] - h // 2, 0), frame.height - h)
    return x, y, w, h


class ModelGrounder:
    """One local vision model asked for one point."""

    def __init__(self, provider):
        self.provider = provider
        if coordinate_space(provider) != NORM1000:
            raise PointerError(f"{provider.name} does not answer on the 0-1000 grid the fast pointer reads")

    async def look(self, target: str, frame: Frame, edge: int = 0) -> Look:
        """Ask once. `edge`: show a copy with this long edge (0: as it is)."""
        shown = shrunk(frame, edge) if edge else frame
        t0 = time.perf_counter()
        first, text = None, ""
        ask = [Message("system", _SYSTEM), Message("user", _ASK.format(target=target))]
        async with aclosing(self.provider.stream(ask, images=[shown], max_tokens=48)) as chunks:
            async for chunk in chunks:
                first = first or time.perf_counter()
                text += chunk
        end = time.perf_counter()
        first = first or end
        look = Look(None, (first - t0) * 1000, (end - first) * 1000, text.strip()[:120])
        if (p := read_point(text)) is not None:
            look.point = normalized_point(*p, frame.width, frame.height)
        return look

    async def again(self, target: str, frame: Frame, at: tuple[int, int]) -> Look:
        """The second look: the same question on an enlarged crop around `at`."""
        from PIL import Image

        from ..capture.gate import encode_jpeg

        x, y, w, h = crop_box(frame, at)
        size = (w * 2, h * 2)
        crop = picture(frame).crop((x, y, x + w, y + h)).resize(size, Image.Resampling.LANCZOS)
        look = await self.look(target, replace(frame, jpeg=encode_jpeg(crop, 85), width=size[0], height=size[1]))
        if look.point:
            look.point = (x + look.point[0] // 2, y + look.point[1] // 2)
        return look


def agree(a: Look, b: Look) -> bool:
    return bool(a.point and b.point) and max(abs(a.point[0] - b.point[0]), abs(a.point[1] - b.point[1])) <= AGREE_PX


class FastPointer:
    name = "fast"

    def __init__(self, book: Book | None, small: ModelGrounder | None, large: ModelGrounder | None, guard=None):
        if not (book or small or large):
            raise PointerError("the fast pointer needs a control book or a local model")
        self.book, self.small, self.large, self.guard = book, small, large, guard

    def known(self, target: str, img) -> Found | None:
        if self.book is None:
            return None
        try:
            return self.book.find(Scene(img), target)
        except MatchUnavailable:
            return None

    async def ground(self, target: str, frame: Frame, should_stop: Callable[[], bool] = lambda: False) -> Ground:
        t0 = time.perf_counter()
        hit = self.known(target, picture(frame))
        out = Ground(None, book_ms=(time.perf_counter() - t0) * 1000)
        if hit:
            out.point, out.tier = (hit.x, hit.y), "book"
            return out
        for tier, model in (("small", self.small), ("large", self.large)):
            if model is None:
                continue
            if should_stop():
                out.why = "stopped"
                return out
            first = await model.look(target, frame, FIRST_EDGE)
            out.looks.append((tier, first))
            if first.point is None:
                out.why = f"the {tier} model does not see it"
                continue
            if should_stop():
                out.why = "stopped"
                return out
            second = await model.again(target, frame, first.point)
            out.looks.append((f"{tier} again", second))
            if agree(first, second):
                out.point, out.tier, out.why = second.point, tier, ""
                return out
            out.why = f"two looks by the {tier} model disagree"
        return out

    def unmoved(self, a: Frame, b: Frame, at: tuple[int, int]) -> bool:
        """Whether the spot looks the same in a newer frame."""
        from PIL import ImageChops, ImageStat

        if (a.width, a.height) != (b.width, b.height):
            return False
        box = (max(0, at[0] - 40), max(0, at[1] - 14), min(a.width, at[0] + 40), min(a.height, at[1] + 14))
        diff = ImageChops.difference(picture(a).crop(box), picture(b).crop(box))
        return sum(ImageStat.Stat(diff).mean) / 3 <= STILL

    async def point(
        self,
        text: str,
        *,
        frames,
        dispatch: Callable[[str], Awaitable[bool]],
        should_stop: Callable[[], bool] = lambda: False,
        stop_after_press: bool = False,
    ) -> PointResult:
        t0 = time.perf_counter()
        asked = instruction(text)
        if asked is None:
            return PointResult("impossible", "the fast pointer only clicks one named control; use other lines for this")
        verb, target = asked
        frame = frames.newest()
        if frame is None:
            return PointResult("error", "no frame")
        if frame.meta.get("blank"):
            return PointResult("error", "the picture of the screen is blank")
        result = PointResult("impossible")
        for _ in range(2):  # once more when the screen moved while a model looked
            if self.guard is not None:
                try:
                    self.guard(frame.jpeg)
                except Exception as exc:
                    return PointResult("error", f"frame guard: {exc}")
            g = await self.ground(target, frame, should_stop)
            result.steps += 1
            result.step_ms.append(g.book_ms + sum(k.first_ms + k.rest_ms for _, k in g.looks))
            if should_stop():
                result.status, result.detail = "stopped", ""
                return result
            if g.point is None:
                result.detail = (
                    f"not sure where {target!r} is ({g.why or 'not a known control'}), so nothing was clicked"
                )
                return result
            now = frames.newest() or frame
            if now is frame or self.unmoved(frame, now, g.point):
                break
            frame = now
        else:
            result.detail = f"the screen kept moving around {target!r}, so nothing was clicked"
            return result
        x, y = g.point
        before = frames.newest() or frame
        line = f"{verb} {x} {y}"
        result.lines.append(line)
        sent = time.perf_counter()
        ok = await dispatch(line)
        result.first_press_ms = (sent - t0) * 1000
        if should_stop():
            result.status = "stopped"
            return result
        if not ok:
            result.status, result.detail = "error", "the click was refused or failed"
            return result
        if stop_after_press:
            result.status = "pressed"
            return result
        changed = await frames.wait_for(lambda f: f.seq > before.seq and visible_change(before, f), CHANGE_TIMEOUT_S)
        if changed is None:
            result.status = "timeout"
            result.detail = f"clicked {target!r} ({g.tier}) but the screen did not change; it was not clicked again"
        else:
            result.status, result.detail = "done", f"{g.tier}: the screen changed after the click"
        return result


def create(cfg, guard=None) -> FastPointer:
    """From config. Every model must be on this computer: these are pictures of the screen."""
    from ..providers import get_provider
    from ..safety.egress import is_local

    def model(spec: str) -> ModelGrounder | None:
        if not spec:
            return None
        if not is_local("provider", spec, cfg):
            raise PointerError(f"the fast pointer only uses models on this computer, not {spec!r}")
        return ModelGrounder(get_provider(spec, cfg))

    book = Book.load(cfg.fast_book) if cfg.fast_book else None
    return FastPointer(book, model(cfg.fast_small), model(cfg.fast_large), guard)
