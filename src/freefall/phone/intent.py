"""Is this utterance a command for Freefall, not nearby talk?"""

from __future__ import annotations

import re

from .. import instant
from ..audio.utterance import is_stop

_WAKE = re.compile(
    r"^(?:(?:hey|ok|okay)\s+)?(?:free\s*fall|فری\s*فال|فریفال)\b[:,.]?\s*",
    re.I,
)
# Urdu and Arabic script. A line written in it is speech for Freefall, not English room talk.
_URDU = re.compile(r"[\u0600-\u06FF]")
_QUESTION = re.compile(
    r"^(what|where|who|when|why|how|which|can you|could you|would you|please|is|are|do|does|did)\b",
    re.I,
)
_COMMAND = re.compile(
    r"^(open|close|click|tap|press|type|write|scroll|search|find|go|show|hide|switch|"
    r"select|copy|paste|undo|save|send|play|pause|stop|mute|unmute|zoom|back|forward|"
    r"reload|refresh|new|next|previous|minimize|maximize|quit|launch|start|tell|read|"
    r"summarize|explain|fill|clear|delete|move|drag|hover|wait|look|check)\b",
    re.I,
)


def strip_wake(text: str) -> str:
    return _WAKE.sub("", (text or "").strip()).strip()


def looks_like_command(text: str) -> bool:
    """True when the words are a request, not leftover room speech."""
    raw = (text or "").strip()
    if not raw:
        return False
    if is_stop(raw):
        return True
    body = strip_wake(raw)
    if body != raw and body:
        return True
    if instant.match(body or raw) is not None:
        return True
    if _QUESTION.search(body) or _COMMAND.search(body):
        return True
    if body.endswith("?") or body.endswith("؟"):
        return True
    if _URDU.search(body):
        return True
    return False
