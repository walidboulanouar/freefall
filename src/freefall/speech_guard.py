"""Keep Freefall from hearing itself, and keep replies free of filler.

Live and the phone leave the mic open. Speaker audio then looks like a new
request, so the agent answers itself. Courtesy lines such as thanks or
welcome also start another turn. These helpers drop that audio and text.
"""

from __future__ import annotations

import re
import time
import unicodedata

# About 13 characters a second of spoken English, plus a short tail.
_CHARS_PER_S = 13.0
PLAYBACK_TAIL_S = 0.45
MIN_VOICE_S = 0.12

_COURTESY = {
    "thanks",
    "thank you",
    "thankyou",
    "thanks a lot",
    "thanks so much",
    "thank you so much",
    "welcome",
    "you're welcome",
    "you are welcome",
    "anytime",
    "no problem",
    "my pleasure",
    "glad to help",
    "happy to help",
}
_FILLER = re.compile(
    r"(?:^|\s+)"
    r"(?:thanks(?:\s+a\s+lot|\s+so\s+much)?|thank you(?:\s+so\s+much)?|"
    r"you(?:'re| are) welcome|welcome|anytime|no problem|my pleasure|"
    r"glad to help|happy to help)"
    r"[.!]?",
    re.I,
)
_WORD = re.compile(r"[a-z0-9\u0600-\u06FF]+", re.I)


def norm(text: str) -> str:
    s = unicodedata.normalize("NFD", (text or "").replace("’", "'").lower())
    s = "".join(ch for ch in s if unicodedata.category(ch) != "Mn")
    return " ".join(_WORD.findall(s))


_COURTESY_NORM = {norm(item) for item in _COURTESY}


def is_courtesy(text: str) -> bool:
    return norm(text) in _COURTESY_NORM


def clean_reply(text: str) -> str:
    """Drop thanks/welcome filler. Empty when nothing useful remains."""
    raw = " ".join((text or "").split())
    if not raw:
        return ""
    if is_courtesy(raw):
        return ""
    cleaned = _FILLER.sub(" ", raw)
    cleaned = " ".join(cleaned.split()).strip(" ,;:")
    if is_courtesy(cleaned):
        return ""
    return cleaned


def is_echo(heard: str, said: str) -> bool:
    """True when the mic transcript is Freefall's own last reply."""
    h, s = norm(heard), norm(said)
    if not h or not s:
        return False
    if h == s or h in s or s in h:
        return True
    hw, sw = set(h.split()), set(s.split())
    if len(hw) < 3:
        return False
    return len(hw & sw) / len(hw) >= 0.7


def playback_seconds(text: str = "", pcm: bytes = b"", rate: int = 24000) -> float:
    if pcm:
        return max(0.35, len(pcm) / 2 / max(1, rate) + PLAYBACK_TAIL_S)
    words = max(1, len((text or "").split()))
    chars = max(len(text or ""), words * 4)
    return max(0.55, chars / _CHARS_PER_S + PLAYBACK_TAIL_S)


class PlaybackGate:
    """Ignore microphone audio while the speakers are still playing a reply."""

    def __init__(self) -> None:
        self.until = 0.0
        self.last_said = ""

    def hold(self, text: str = "", pcm: bytes = b"", rate: int = 24000, now: float | None = None) -> None:
        said = clean_reply(text) or (text or "").strip()
        if said:
            self.last_said = said
        stamp = time.monotonic() if now is None else now
        self.until = max(self.until, stamp + playback_seconds(said, pcm, rate))

    def blocked(self, now: float | None = None) -> bool:
        stamp = time.monotonic() if now is None else now
        return stamp < self.until

    def ignore_transcript(self, text: str) -> bool:
        return is_courtesy(text) or is_echo(text, self.last_said)
