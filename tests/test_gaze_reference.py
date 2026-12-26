"""Check the reference the planner receives, using only APIs shared with main."""

import asyncio
import json
from io import BytesIO

import pytest
from PIL import Image, ImageDraw

from freefall.act.ax import AXElement
from freefall.capture.gate import encode_jpeg
from freefall.config import Config
from freefall.providers.fake import FakeProvider
from freefall.server.session import HEADER, Session
from freefall.types import DisplayGeometry


@pytest.mark.parametrize("cursor_x, visible", [(-1, True), (0, False)], ids=["inside", "other-display"])
def test_cursor_reference_stays_on_shared_display(tmp_path, cursor_x, visible):
    """The shared display ends immediately to the left of the main display."""

    async def run():
        session = Session(Config(provider="fake:demo", decider="local", data_dir=str(tmp_path)))
        try:
            await session.create({"mode": "dry-run"})
            session.media(HEADER.pack(1, 0.1, 1) + encode_jpeg(Image.new("RGB", (240, 160), "white")))
            session.ring.newest().display = DisplayGeometry(2, -480, 0, 480, 320, 2)
            model = FakeProvider(script='done "recorded"\n')
            brain = session.brain(model=model)
            brain.cursor = lambda: (cursor_x, 60)
            reads = []

            def elements(x, y):
                reads.append((x, y))
                return [AXElement(role="AXLink", title="Post under pointer")]

            brain.ax_chain = elements
            await brain.run("Show this discussion")
            context = model.calls[0]["messages"][-1].content
            assert ("Post under pointer" in context) == visible
            assert reads == ([(cursor_x, 60)] if visible else [])
        finally:
            await session.close()

    asyncio.run(run())


def test_same_words_different_posts(tmp_path):
    feed = Image.new("RGB", (240, 160), "white")
    draw = ImageDraw.Draw(feed)
    for row in range(5):
        draw.text((12, row * 32 + 8), f"Discussion {row + 1}", fill="black")
        draw.line((0, row * 32, 239, row * 32), fill="gray")
    jpeg = encode_jpeg(feed)

    class Recorder(FakeProvider):
        async def stream(self, messages, *, images, **kwargs):
            self.calls.append(images[-1].jpeg)
            yield 'done "recorded"\n'

    def marked_rows(data):
        with Image.open(BytesIO(data)) as image:
            return sorted({y // 32 + 1 for y in range(160) if is_magenta(image.getpixel((160, y)))})

    def is_magenta(rgb):
        red, green, blue = rgb
        return red > 190 and green < 85 and blue > 140

    async def run():
        cfg = Config(provider="fake:demo", decider="local", data_dir=str(tmp_path))
        session = Session(cfg)
        try:
            await session.create({"mode": "dry-run", "capabilities": ["gaze"]})
            session.media(HEADER.pack(1, 0.1, 1) + jpeg)
            model = Recorder()
            for point in ([160, 16, 12], [160, 112, 12], []):
                meta = {"seq": 1, "gaze": point}
                await session.receive(json.dumps({"type": "media.frame.meta", "data": meta}))
                await session.brain(model=model).run("Show this discussion")
                assert session.ring.newest().jpeg == jpeg
            assert [marked_rows(data) for data in model.calls] == [[1], [4], []]
        finally:
            await session.close()

    asyncio.run(run())
