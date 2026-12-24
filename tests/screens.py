"""Test pictures that count as a real screen.

A picture of one flat colour is what the app sends when it captured nothing,
and no click is made on it (capture/real.py). Tests that click need a picture
with something on it.
"""

from PIL import Image


def screen(size, color="white"):
    """A plain picture of `color` with a small mark in its bottom right corner."""
    im = Image.new("RGB", size, color)
    mark = "black" if sum(im.getpixel((0, 0))) > 382 else "white"
    w, h = size
    im.paste(mark, (w - 16, h - 16, w, h))
    return im
