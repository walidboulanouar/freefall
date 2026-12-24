"""The frame as a model that answers in resized pixels should see it."""

from __future__ import annotations

from dataclasses import replace
from io import BytesIO

from PIL import Image

from ..commands import RESIZED, resized_size
from ..types import Frame
from .gate import encode_jpeg

MODEL_JPEG_QUALITY = 85  # encoded a second time, so a little above the capture's own


def model_view(frame: Frame, space: str) -> Frame:
    """`frame` unchanged, except in RESIZED space: then resized to the size
    the model's coordinates are read in (commands.resized_size). Raises when
    the picture cannot be read: coordinates on it would mean nothing."""
    if space != RESIZED:
        return frame
    w, h = resized_size(frame.width, frame.height)
    if (w, h) == (frame.width, frame.height):
        return frame
    with Image.open(BytesIO(frame.jpeg)) as im:
        small = im.convert("RGB").resize((w, h), Image.Resampling.LANCZOS)
    return replace(frame, jpeg=encode_jpeg(small, MODEL_JPEG_QUALITY), width=w, height=h)
