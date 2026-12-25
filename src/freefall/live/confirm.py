"""Hands-free voice confirmation helpers for Live sessions.

While a ``confirm.request`` countdown is open (ConfirmPill on the client), a
Live backend can resolve it from a short, exact whole-utterance reply:

- Approve phrases ("confirm", "yes", "approve", "proceed", ...) resolve True
  only after ``CONFIRM_SETTLE_S`` and outside the TTS echo guard.
- Decline phrases ("cancel", "no", "don't confirm", "not now", "skip", ...)
  resolve False while keeping Live active.
- Hard stop phrases ("stop", "abort", "halt", "freeze", ...) resolve False and
  pause Live even if speech began before the confirmation appeared.

Questions, partial phrases, and unrecognized speech return ``None`` so they
never auto-approve or dismiss the confirmation countdown.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from .. import commands
from ..audio.utterance import _LEAD, _TRAIL, _norm, clean_transcript, is_stop
from ..instant import _close_quit_keys
from ..platforms import resolve_platform
from ..safety.gate import CLOSE_COMBOS, WINDOWS_CLOSE_COMBOS, _unside

CONFIRM_SETTLE_S = 0.6
TTS_ECHO_GUARD_S = 0.6
CONFIRM_STALE_WINDOW_S = 1.5
# Deliberately free of confirm/cancel/yes/no trigger words so TTS echo cannot
# answer an open confirmation prompt.
CONFIRM_PROMPT_REPLY = "Click Now, or speak."

_CONFIRM_APPROVE_WORDS = frozenset(
    _norm(w)
    for w in (
        "confirm",
        "confirmed",
        "confirm it",
        "confirm that",
        "confirm close",
        "confirm closing",
        "confirm quit",
        "confirm action",
        "yes",
        "yes confirm",
        "yes do it",
        "yes go ahead",
        "yes proceed",
        "yeah",
        "yep",
        "yup",
        "approve",
        "approved",
        "approve it",
        "approve that",
        "proceed",
        "go ahead",
        "do it",
        "do it now",
        "run it",
    )
)
_CONFIRM_APPROVE_REPEAT = frozenset(_norm(w) for w in ("confirm", "yes", "yeah", "yep", "yup", "approve", "proceed"))

_CONFIRM_DENY_WORDS = frozenset(
    _norm(w)
    for w in (
        "no",
        "nope",
        "nah",
        "no thanks",
        "no thank you",
        "no cancel",
        "no stop",
        "deny",
        "denied",
        "decline",
        "declined",
        "reject",
        "don't",
        "dont",
        "do not",
        "don't confirm",
        "do not confirm",
        "no don't confirm",
        "don't approve",
        "do not approve",
        "don't proceed",
        "do not proceed",
        "don't do it",
        "do not do it",
        "don't do that",
        "do not do that",
        "don't close",
        "do not close",
        "don't close it",
        "do not close it",
        "don't quit",
        "do not quit",
        "don't quit it",
        "do not quit it",
        "not now",
        "skip",
        "skip it",
    )
)
_CONFIRM_DENY_REPEAT = frozenset(_norm(w) for w in ("no", "nope", "nah", "cancel", "stop", "deny", "decline", "reject"))
_HARD_STOP_WORDS = frozenset(
    _norm(w) for w in ("stop", "stop it", "stop now", "stop that", "stop stop", "abort", "halt", "freeze")
)


@dataclass
class PendingConfirm:
    """Tracks the single active ``confirm.request`` waiting for an answer."""

    confirm_id: str
    shown_at: float
    summary: str = ""


def _strip_polite(text: str) -> str:
    s = _norm(clean_transcript(text))
    return _TRAIL.sub("", _LEAD.sub("", s)).strip()


def classify_confirm_reply(text: str) -> bool | None:
    """Return True (approve), False (decline), or None for a whole-utterance reply.

    Questions (ending with '?') and non-exact phrases (like 'what does confirm
    mean') always return None so they never auto-approve.
    """
    cleaned = clean_transcript(text).strip()
    if not cleaned or cleaned.endswith("?"):
        return None
    s = _strip_polite(cleaned)
    if not s:
        return None
    parts = s.split()
    if is_stop(cleaned) or s in _CONFIRM_DENY_WORDS:
        return False
    if len(parts) in (2, 3) and len(set(parts)) == 1 and parts[0] in _CONFIRM_DENY_REPEAT:
        return False
    if s in _CONFIRM_APPROVE_WORDS:
        return True
    if len(parts) in (2, 3) and len(set(parts)) == 1 and parts[0] in _CONFIRM_APPROVE_REPEAT:
        return True
    return None


def is_hard_stop(text: str) -> bool:
    """True for stop words that should decline a confirmation and pause Live."""
    cleaned = clean_transcript(text).strip()
    if not cleaned or cleaned.endswith("?"):
        return False
    s = _strip_polite(cleaned)
    if s in _HARD_STOP_WORDS:
        return True
    parts = s.split()
    return len(parts) in (2, 3) and len(set(parts)) == 1 and parts[0] == "stop"


def act_lines_need_confirm(lines: Sequence[str], platform: str | None = None) -> bool:
    """True if any command line presses a CLOSE_COMBOS / WINDOWS_CLOSE_COMBOS chord."""
    combos = CLOSE_COMBOS if resolve_platform(platform) == "macos" else (CLOSE_COMBOS + WINDOWS_CLOSE_COMBOS)
    for raw in lines:
        parsed = commands.parse_line(raw)
        if not isinstance(parsed, commands.Command) or parsed.verb != "press":
            continue
        raw_keys = parsed.args.get("keys") or ()
        key_set = {_unside(k) for k in raw_keys}
        if any(c <= key_set for c in combos):
            return True
    return False


def sanitize_confirm_reply(text: str, act_lines: Sequence[str], platform: str | None = None) -> str:
    """Replace model-generated prompt speech when commands trigger close/quit confirmation."""
    if act_lines and act_lines_need_confirm(act_lines, platform):
        return CONFIRM_PROMPT_REPLY
    return text


def match_close_quit_keys(text: str, platform: str | None = None) -> tuple[str, ...] | None:
    """Match unambiguous close-window/tab or quit-this-app phrases to a key chord.

    Returned chords still go through ``SafetyGate.CLOSE_COMBOS`` /
    ``WINDOWS_CLOSE_COMBOS`` so confirmation is never bypassed.
    """
    cleaned = clean_transcript(text).strip()
    if not cleaned or cleaned.endswith("?"):
        return None
    s = _strip_polite(cleaned)
    if not s:
        return None
    return _close_quit_keys(s, platform)
