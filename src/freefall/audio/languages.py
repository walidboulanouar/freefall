"""Spoken-language codes for speech-to-text and the planner (no HTTP clients:
the brain reads these at start, before the speech clients load)."""

from __future__ import annotations

import re

# Codes for the languages the docs and the app offer. Any ISO 639-1 code works.
LANGUAGES = {
    "en": "English",
    "es": "Spanish",
    "fr": "French",
    "de": "German",
    "pt": "Portuguese",
    "ar": "Arabic",
    "hi": "Hindi",
    "my": "Burmese",
    "zh": "Chinese",
    "ja": "Japanese",
    "ko": "Korean",
    "ru": "Russian",
    "it": "Italian",
    "nl": "Dutch",
    "pl": "Polish",
    "tr": "Turkish",
    "uk": "Ukrainian",
}
_CODE = re.compile(r"^[a-z]{2,3}$")


def normalize_language(code: str | None) -> str:
    """ "es", "ES", "pt-BR", "pt_BR" -> "es", "es", "pt", "pt". "" or "auto" -> "".

    Whisper takes the bare ISO 639-1 code; the region only matters to the
    planner, which reads the same language either way."""
    raw = (code or "").strip().lower().replace("_", "-")
    if raw in {"", "auto", "detect"}:
        return ""
    base = raw.split("-", 1)[0]
    if not _CODE.match(base):
        raise ValueError(f"unknown language {code!r}: use an ISO 639-1 code such as es, fr or pt-BR, or auto")
    return base


def language_name(code: str | None) -> str:
    base = normalize_language(code)
    return LANGUAGES.get(base, base)


def language_phrase(code: str | None) -> str:
    """How a prompt names the spoken language.

    The language's own name when Freefall knows the code, and a labelled code
    when it does not: a bare code reads as a word ("the user speaks my"), so
    one Freefall cannot name is written as the code it is. The code sent to
    the speech services stays the normalized ISO 639-1 one either way."""
    base = normalize_language(code)
    if not base:
        return ""
    return LANGUAGES.get(base) or f'the language with ISO 639-1 code "{base}"'
