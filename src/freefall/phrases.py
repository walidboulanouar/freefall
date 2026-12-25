"""The user's own instant commands: a phrase in their words, one command to run.

`freefall phrases add "neue notiz" "press cmd+n" --app Notes` makes "Neue
Notiz." run `press cmd+n` while Notes is in front, with no model call. The
right side is a request instant.py already understands, so a phrase can do
nothing the user could not say directly, and its line passes the same safety
gate and mode. Phrases are kept in one owner-only JSON file in the data folder
(~/.freefall/phrases.json) and never reach a model.
"""

from __future__ import annotations

import json
import unicodedata
from dataclasses import asdict, dataclass

from . import instant
from .app_notes import AppNotesError, OwnerFile, app_key, check_app
from .audio.utterance import is_stop
from .redact import redact
from .typed_text import kind_of

FILE_NAME = "phrases.json"
MAX_PHRASES = 100
MAX_SAY = 80
_JOINERS = "\u200c\u200d"  # Persian and Indic spelling, not printable to Python


class PhraseError(AppNotesError):
    """A phrase the store refuses, or a file it will not overwrite."""


@dataclass(frozen=True)
class Phrase:
    say: str
    do: str
    app: str = ""  # empty: any app


def phrase_key(text: str) -> str:
    """How a request is compared with a phrase: case, punctuation, spacing and
    a "please" around it do not matter, since dictation adds all four. Accents
    and vowel signs do."""
    text = instant.strip_polite(unicodedata.normalize("NFC", text).replace("’", "'"))
    kept = (
        " " if unicodedata.category(c)[0] == "P" and c not in "'-" else c for c in text.casefold() if c not in _JOINERS
    )
    return " ".join("".join(kept).split()).strip(" '-")


def _check(say: str, do: str, app: str) -> Phrase:
    if not all(isinstance(v, str) for v in (say, do, app)):
        raise PhraseError("a phrase, its command and its app are text")
    say, do = " ".join(say.split()), do.strip()
    if not phrase_key(say):
        raise PhraseError("the phrase is empty")
    if len(say) > MAX_SAY or not say.translate({ord(c): None for c in _JOINERS}).isprintable():
        raise PhraseError(f"a phrase is one line of at most {MAX_SAY} characters")
    if is_stop(say):
        raise PhraseError(f'"{say}" always stops Freefall, so it cannot run something else')
    # A browser is assumed here: "new tab" is a fine command that simply will
    # not match in other apps.
    intent = instant.match(do, app="Safari")
    if intent is None:
        raise PhraseError(
            f"{do!r} is not an instant command. Use one such as: press cmd+n, open Notes, new tab, scroll down, "
            'type "See you soon" (quote the text)'
        )
    if intent.kind == "type" and (redact(intent.text) != intent.text or kind_of(intent.text) == "card number"):
        raise PhraseError("that text looks like a key or a card number, and phrases are stored as plain text")
    return Phrase(say, do, check_app(app) if app.strip() else "")


def _same(p: Phrase, say: str, app: str) -> bool:
    return phrase_key(p.say) == phrase_key(say) and app_key(p.app) == app_key(app)


class Phrases(OwnerFile):
    file_name = FILE_NAME
    what = "phrases"

    def all(self) -> list[Phrase]:
        """The stored phrases; raises PhraseError when the file is unreadable."""
        try:
            raw = json.loads(self.path.read_text(encoding="utf-8"))
        except FileNotFoundError:
            return []
        except (OSError, ValueError) as exc:
            raise PhraseError(f"cannot read {self.path}: {exc}") from exc
        if not isinstance(raw, dict) or not isinstance(raw.get("phrases"), list):
            raise PhraseError(f"cannot read {self.path}: no phrases list")
        if raw.get("version") != 1:
            raise PhraseError(f"cannot read {self.path}: unsupported phrases version")
        # The file can be edited by hand: keep only what `add` would accept.
        out: list[Phrase] = []
        for item in raw["phrases"]:
            if not isinstance(item, dict) or len(out) >= MAX_PHRASES:
                continue
            try:
                out.append(_check(item.get("say", ""), item.get("do", ""), item.get("app", "")))
            except AppNotesError:
                continue
        return out

    def command_for(self, text: str, app: str | None) -> str | None:
        """The command `text` stands for in `app`, or None. A phrase for this
        app wins over one for any app. Never raises: a broken file means no
        phrases, not a failed request."""
        key = phrase_key(text) if len(text) <= 2 * MAX_SAY else ""
        if not key:
            return None
        try:
            hits = [p for p in self.all() if phrase_key(p.say) == key]
        except AppNotesError:
            return None
        here = app_key(app or "")
        return next(
            (p.do for p in hits if p.app and app_key(p.app) == here), next((p.do for p in hits if not p.app), None)
        )

    def _save(self, phrases: list[Phrase]) -> None:
        if phrases:
            self._replace({"version": 1, "phrases": [asdict(p) for p in phrases]})
        else:
            self._unlink()

    def add(self, say: str, do: str, app: str = "") -> tuple[Phrase, bool]:
        """Store a phrase; returns it and whether it replaced an older one."""
        new = _check(say, do, app)
        with self._locked():
            old = self.all()
            kept = [p for p in old if not _same(p, new.say, new.app)]
            if len(kept) >= MAX_PHRASES:
                raise PhraseError(f"at most {MAX_PHRASES} phrases are kept; remove one first")
            self._save([*kept, new])
        return new, len(kept) < len(old)

    def remove(self, say: str, app: str = "") -> bool:
        with self._locked():
            old = self.all()
            kept = [p for p in old if not _same(p, say, app)]
            if len(kept) == len(old):
                return False
            self._save(kept)
        return True

    def clear(self) -> None:
        with self._locked():
            self._unlink()
