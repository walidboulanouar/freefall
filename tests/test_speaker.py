"""Owner voiceprint: same voice matches, a different voice does not."""

import math

import pytest

from freefall.audio.speaker import SpeakerBook, embed, similarity
from freefall.phone.intent import looks_like_command, strip_wake


@pytest.fixture(autouse=True)
def _fallback_print(monkeypatch):
    monkeypatch.setenv("FREEFALL_SPEAKER_MODEL", "off")


def voice(f0: float, formant: float, seconds: float = 1.0, rate: int = 16000) -> bytes:
    out = bytearray()
    for i in range(int(seconds * rate)):
        t = i / rate
        # A few harmonics plus a formant-like boost: two speakers differ in both.
        s = (
            0.45 * math.sin(2 * math.pi * f0 * t)
            + 0.25 * math.sin(2 * math.pi * 2 * f0 * t)
            + 0.18 * math.sin(2 * math.pi * formant * t)
            + 0.08 * math.sin(2 * math.pi * 3 * f0 * t)
        )
        v = int(max(-1.0, min(1.0, s)) * 20000)
        out += int(v).to_bytes(2, "little", signed=True)
    return bytes(out)


def test_same_voice_matches_and_another_voice_does_not(tmp_path):
    owner_a = voice(140, 700)
    owner_b = voice(142, 710)
    other = voice(240, 1400)
    book = SpeakerBook(tmp_path / "voice.json", threshold=0.86)
    assert book.enroll([(owner_a, 16000), (owner_b, 16000)])
    ok, score = book.matches(voice(141, 705), 16000)
    assert ok, score
    bad, other_score = book.matches(other, 16000)
    assert not bad, other_score
    assert score > other_score


def test_embed_needs_enough_speech():
    assert embed(b"\x00\x00" * 100, 16000) is None
    a, b = embed(voice(150, 800), 16000), embed(voice(150, 800), 16000)
    assert a and b and similarity(a, b) > 0.99


def test_command_intent():
    assert looks_like_command("Freefall, open Safari")
    assert strip_wake("Hey Freefall, scroll down") == "scroll down"
    assert strip_wake("Freefall. Open Safari and scroll down.") == "Open Safari and scroll down."
    assert looks_like_command("سفاری کھولو")
    assert strip_wake("فری فال سفاری کھولو") == "سفاری کھولو"
    assert looks_like_command("scroll down")
    assert looks_like_command("what is on the screen?")
    assert not looks_like_command("yeah")
    assert not looks_like_command("I was talking to Sam about lunch")
