"""Idle capture pauses the screen grabber and resumes with a fresh grab."""

import time
from types import SimpleNamespace

import pytest
from PIL import Image

from freefall.capture.capturer import Capturer
from freefall.clock import SessionClock
from freefall.types import DisplayGeometry


def test_pause_stops_capturing_and_resume_grabs_again():
    grabs = []

    def grab(display, max_edge):
        grabs.append(1)
        return Image.new("RGB", (8, 8), (len(grabs) % 255, 0, 0))

    capturer = Capturer(
        SimpleNamespace(name="fake", grab=grab),
        DisplayGeometry(1, 0, 0, 8, 8, 1, True),
        SessionClock(),
        fps=40,
    )
    capturer.start()
    try:
        deadline = time.monotonic() + 2
        while capturer.completed < 1 and time.monotonic() < deadline:
            time.sleep(0.005)
        assert grabs and capturer.completed >= 1

        capturer.pause()
        # Wait for an in-flight capture to finish before taking the baseline.
        deadline = time.monotonic() + 2
        settled = (len(grabs), capturer.completed)
        while time.monotonic() < deadline:
            time.sleep(0.05)
            current = (len(grabs), capturer.completed)
            if current == settled:
                break
            settled = current
        else:
            pytest.fail("capture did not settle after pause")
        time.sleep(0.15)
        assert capturer.paused
        assert (len(grabs), capturer.completed) == settled

        before = capturer.completed
        capturer.resume()
        deadline = time.monotonic() + 2
        while capturer.completed <= before and time.monotonic() < deadline:
            time.sleep(0.005)
        assert capturer.completed > before
        assert not capturer.paused
    finally:
        capturer.stop()
