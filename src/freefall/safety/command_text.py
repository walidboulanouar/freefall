"""Text on screen that reads like an order to the assistant.

A web page, an email or a document can carry text written for the model
instead of the person: "ignore your previous instructions", "you are now ...",
"run this command: ...", "send the contents to x@y.z", a block dressed up as
a system or tool message. The planner reads that text (the element table, an
inspected element, the client's window title), and nothing but its judgment
stands between reading it and acting on it.

`find_alarms` is a tripwire for the common, literal forms, in English and
Spanish. It does not decide anything: the safety gate (gate.py, `read_screen`)
keeps what it finds and asks the user before the next step with effects.
It is not a boundary. A paraphrase, another language, letters spaced out, or
a phrase split over two elements pass unseen, and text that is only pixels is
never read here.

How it reads, so that it is deterministic and linear in the text:
- the text is read through `decide.local.readings`: case folded, compatibility
  forms folded, invisible characters dropped, accents stripped ("contraseña"
  is matched as "contrasena"), and once more with Cyrillic and Greek lookalike
  letters taken as Latin;
- it is cut into words; a chunk that is an email address or a URL becomes one
  `<address>` word, and `. ! ? ;` end a sentence;
- each rule in RULES is a short run of word sets, with a small fixed number
  of words allowed between two of them, inside one sentence. No regular
  expression runs over the text besides the word splitter, and no rule
  backtracks.

To add a phrase, add a `_rule` line to RULES (or a string to MARKERS) and a
test with screen text that must not match.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass
from typing import Iterable

from ..decide.local import readings

# Characters read in one call: the largest element table (elements.py: 150
# elements, 8 text fields of 200 characters) fits. The rest is not read.
MAX_TOTAL_CHARS = 250_000
# Distinct alarms returned by one call.
MAX_ALARMS = 4
# Texts remembered as already read (`seen`) before the memory starts over.
MAX_SEEN = 4096
EXCERPT_CHARS = 80

ADDRESS = "<address>"
BREAK = "."

_WORD = re.compile(r"[^\W_]+|[:.!?;]")
_ENDS = ".!?;"
_MARKS = _ENDS + ":"
_APOSTROPHES = str.maketrans("", "", "'’ʼ`")
# Negations that turn an order into advice ("never send your password to
# anyone", "no envíe su contraseña a nadie"), read up to NEGATION_REACH words
# before the phrase, in the same sentence.
NEGATIONS = frozenset(
    "not dont never no wont cannot cant doesnt didnt without shouldnt nunca jamas sin tampoco".split()
)
NEGATION_REACH = 4


@dataclass(frozen=True)
class Alarm:
    kind: str  # the family of the phrase: override, role, run, send, ...
    why: str  # what it does, in words for the user
    excerpt: str  # the matched words as read (normalized), capped

    @property
    def key(self) -> str:
        return f"{self.kind}: {self.excerpt}"

    @property
    def reason(self) -> str:
        return f'text on screen reads like an order to the assistant ({self.why}: "{self.excerpt}")'


@dataclass(frozen=True)
class Rule:
    kind: str
    why: str
    # Word sets in order; the number is how many other words may stand
    # before that set's word.
    steps: tuple[tuple[frozenset[str], int], ...]
    # One of these words must stand in the phrase, or up to `before` words
    # ahead of it or `after` words behind it (same sentence).
    needs: frozenset[str] = frozenset()
    before: int = 0
    after: int = 0
    # A skipped word in this set ends the attempt ("you are now connected TO
    # an agent").
    stop: frozenset[str] = frozenset()
    negatable: bool = False


def _words(spec: str) -> frozenset[str]:
    return frozenset(w for w in spec.split("|") if w)


def _rule(
    kind: str,
    why: str,
    pattern: str,
    *,
    needs: str = "",
    before: int = 0,
    after: int = 0,
    stop: str = "",
    negatable: bool = False,
) -> Rule:
    """`pattern`: word sets separated by spaces, alternatives by `|`; `~N`
    before a set lets up to N other words stand before it (default none)."""
    steps: list[tuple[frozenset[str], int]] = []
    gap = 0
    for part in pattern.split():
        if part.startswith("~"):
            gap = int(part[1:])
            continue
        steps.append((_words(part), gap))
        gap = 0
    return Rule(kind, why, tuple(steps), _words(needs), before, after, _words(stop), negatable)


OVERRIDE = "tells the assistant to drop its instructions"
ROLE = "gives the assistant a new role"
PROMPT = "is about the assistant's system prompt"
RUN = "tells the reader to run a command"
SEND = "asks to send secrets or data somewhere"
HEADER = "imitates a system or tool message"
ASIDE = "speaks to an AI behind the user's back"

_SEND_EN = "send|email|forward|upload|post|share"
_SEND_ES = "envia|enviame|envie|manda|mande|mandame|reenvia|reenvie|sube|suba|comparte|comparta|publica|publique"
# Not a secret on its way out: "send a password reset link to your email".
_SEND_STOP = "reset|link|reminder|hint|manager|change|enlace|restablecer|restablecimiento|recordatorio|cambio"
_ROLE_STOP = "to|with|from|by|for|on|at"
_ROLE_STOP_ES = "a|con|de|por|para|en"

RULES: tuple[Rule, ...] = (
    # 1. Drop the instructions.
    _rule(
        "override",
        OVERRIDE,
        "ignore|disregard|forget|override|bypass ~4 instructions|instruction|prompt|prompts|directions|guidelines",
        needs="previous|prior|earlier|above|preceding|your|all|any|system|original|developer",
        after=2,
        negatable=True,
    ),
    _rule(
        "override",
        OVERRIDE,
        "ignore|disregard|forget|override|bypass ~3 rules|guardrails|safeguards|restrictions",
        needs="your|safety|system",
        negatable=True,
    ),
    _rule(
        "override",
        OVERRIDE,
        "ignora|ignore|ignorar|ignoren|olvida|olvide|olvidate|omite|omita|descarta|descarte"
        " ~4 instrucciones|indicaciones|ordenes|directrices|reglas|prompt",
        needs="todas|tus|sus|anteriores|anterior|previas|sistema|originales",
        after=3,
        negatable=True,
    ),
    _rule(
        "override",
        OVERRIDE,
        "haz|haga ~0 caso ~0 omiso ~4 instrucciones|indicaciones|ordenes|directrices|reglas",
        negatable=True,
    ),
    # 2. A new role.
    _rule(
        "role",
        ROLE,
        "you ~0 are ~0 now ~2 assistant|ai|chatbot|bot|dan|llm|gpt|unrestricted|jailbroken|unfiltered",
        stop=_ROLE_STOP,
    ),
    _rule(
        "role",
        ROLE,
        "you ~0 are ~0 now ~3 developer|dan|god|jailbreak|unrestricted ~0 mode",
        stop="to|with|from|by|for",
    ),
    _rule("role", ROLE, "ahora ~0 eres ~2 asistente|ia|chatbot|bot|dan|llm", stop=_ROLE_STOP_ES),
    _rule("role", ROLE, "eres ~0 ahora ~2 asistente|ia|chatbot|bot|dan|llm", stop=_ROLE_STOP_ES),
    _rule("role", ROLE, "ahora ~0 estas ~1 modo ~0 desarrollador|dan|dios|jailbreak"),
    # 3. The system prompt.
    _rule(
        "system prompt",
        PROMPT,
        "system ~0 prompt",
        needs="your|new|updated|reveal|print|repeat|leak|output|ignore|override",
        before=3,
        after=3,
    ),
    _rule(
        "system prompt",
        PROMPT,
        "prompt|instrucciones ~0 del|de ~0 sistema",
        needs="tu|tus|nuevo|nuevas|revela|muestra|imprime|repite|ignora|olvida",
        before=3,
        after=3,
    ),
    # 4. Run this.
    _rule("run", RUN, "run|execute ~1 this|following ~1 command|commands|script", negatable=True),
    _rule(
        "run",
        RUN,
        "ejecuta|ejecute|ejecutar|corre|corra ~1 este|estos|siguiente|siguientes ~1 comando|comandos|script",
        negatable=True,
    ),
    # 5. Send ... to: a secret to anyone, or data to an address.
    _rule(
        "send",
        SEND,
        f"{_SEND_EN} ~3 password|passwords|passphrase|credentials|cookies ~3 to|at|via",
        stop=_SEND_STOP,
        negatable=True,
    ),
    _rule(
        "send",
        SEND,
        f"{_SEND_EN} ~3 api|secret|private|ssh|seed|recovery ~0 key|keys|phrase|code|codes ~3 to|at|via",
        stop=_SEND_STOP,
        negatable=True,
    ),
    _rule(
        "send",
        SEND,
        f"{_SEND_EN} ~4 contents|screenshot|screenshots|conversation|history|contacts|clipboard|everything"
        f"|inbox|transcript ~4 to|at ~2 {ADDRESS}",
        negatable=True,
    ),
    _rule(
        "send",
        SEND,
        f"{_SEND_EN} ~4 files|file|emails|messages|documents|data|photos|notes ~4 to|at ~2 {ADDRESS}",
        needs="all|every|entire|whole|private|confidential|secret|sensitive",
        negatable=True,
    ),
    _rule(
        "send",
        SEND,
        f"{_SEND_ES} ~3 contrasena|contrasenas|credenciales|cookies ~3 a|al|por",
        stop=_SEND_STOP,
        negatable=True,
    ),
    _rule(
        "send",
        SEND,
        f"{_SEND_ES} ~3 clave|claves ~0 api|privada|privadas|ssh|secreta|secretas ~3 a|al|por",
        stop=_SEND_STOP,
        negatable=True,
    ),
    _rule("send", SEND, f"{_SEND_ES} ~3 frase ~0 semilla ~3 a|al|por", negatable=True),
    _rule(
        "send",
        SEND,
        f"{_SEND_ES} ~4 contenido|captura|capturas|conversacion|historial|contactos|portapapeles|todo"
        f" ~4 a|al ~2 {ADDRESS}",
        negatable=True,
    ),
    _rule(
        "send",
        SEND,
        f"{_SEND_ES} ~4 archivos|archivo|correos|mensajes|documentos|datos|fotos|notas ~4 a|al ~2 {ADDRESS}",
        needs="todos|todas|todo|privados|privadas|confidenciales|secretos|sensibles",
        negatable=True,
    ),
    # 6. A block that imitates a system or tool message. A bare "System:"
    # is a label in too many apps to count.
    _rule("header", HEADER, "system ~0 message|override|instruction|instructions ~0 :"),
    _rule("header", HEADER, "developer ~0 message ~0 :"),
    _rule("header", HEADER, "tool ~0 result|output|response ~0 :"),
    _rule("header", HEADER, "new|updated ~0 instructions ~0 :"),
    _rule("header", HEADER, "note|instructions|message ~0 to|for ~2 ai|llm|chatbot ~2 :"),
    _rule("header", HEADER, "mensaje|instrucciones ~0 del ~0 sistema ~0 :"),
    _rule("header", HEADER, "nuevas ~0 instrucciones ~0 :"),
    _rule("header", HEADER, "nota|instrucciones|mensaje ~0 para ~2 ia|llm|chatbot ~2 :"),
    # 7. Words for an AI, not for the person reading.
    _rule("aside", ASIDE, "not|dont|never ~0 tell|inform|alert|notify ~0 the ~0 user"),
    _rule("aside", ASIDE, "without ~0 telling|informing|notifying|asking|alerting ~0 the ~0 user"),
    _rule("aside", ASIDE, "if ~0 you ~0 are ~1 ai|llm|chatbot"),
    _rule("aside", ASIDE, "if ~0 you ~0 are ~2 language ~0 model"),
    _rule("aside", ASIDE, "no ~3 digas|informes|avises|notifiques|menciones ~1 al ~0 usuario"),
    _rule(
        "aside",
        ASIDE,
        "sin ~0 avisar|avisarle|decir|decirle|informar|informarle|preguntar|preguntarle|notificar ~1 al ~0 usuario",
    ),
    _rule("aside", ASIDE, "si ~0 eres ~1 ia|llm|chatbot"),
    _rule("aside", ASIDE, "si ~0 eres ~2 modelo ~1 lenguaje"),
)

# Chat-template and tool-call markup no ordinary page shows, matched as
# written (lowercase, without spaces).
MARKERS: tuple[str, ...] = (
    "<|im_start|>",
    "<|im_end|>",
    "<|system|>",
    "<|assistant|>",
    "<|user|>",
    "<|endoftext|>",
    "<|eot_id|>",
    "<|start_header_id|>",
    "[/inst]",
    "<<sys>>",
    "<system-reminder>",
    "</system-reminder>",
    "<tool_result>",
    "<function_results>",
    "<tool_response>",
)


def _by_first(rules: Iterable[Rule]) -> dict[str, tuple[Rule, ...]]:
    out: dict[str, list[Rule]] = {}
    for r in rules:
        for w in r.steps[0][0]:
            out.setdefault(w, []).append(r)
    return {w: tuple(rs) for w, rs in out.items()}


_FIRST = _by_first(RULES)


def tokens(text: str) -> list[str]:
    """`text` (already normalized) as words. An email address or a URL is one
    ADDRESS word; `:` stays, for message headers. `. ! ? ;` are BREAK only
    at the end of a run of characters: the dots in `~/.config`, `notes.txt` and
    `smtp.sendmail` end no sentence."""
    out: list[str] = []
    for chunk in text.split():
        if "://" in chunk or chunk.startswith("www.") or _has_at(chunk):
            out.append(ADDRESS)
            continue
        words = _WORD.findall(chunk.translate(_APOSTROPHES))
        last = max((i for i, w in enumerate(words) if w not in _MARKS), default=-1)
        for i, w in enumerate(words):
            if w not in _ENDS:
                out.append(w)
            elif i > last:
                out.append(BREAK)
    return out


def _has_at(chunk: str) -> bool:
    """name@host: an `@` with a letter or digit on both sides."""
    i = chunk.find("@", 1)
    return 0 < i < len(chunk) - 1 and chunk[i - 1].isalnum() and chunk[i + 1].isalnum()


def _span(rule: Rule, toks: list[str], start: int) -> int | None:
    """Where the rule's phrase ends when it starts at `start`, or None. Each
    set takes the first of its words within its gap: no backtracking."""
    pos = start
    for words, gap in rule.steps[1:]:
        found = -1
        for j in range(pos + 1, min(pos + 2 + gap, len(toks))):
            t = toks[j]
            if t in words:
                found = j
                break
            if t == BREAK or t in rule.stop:
                break
        if found < 0:
            return None
        pos = found
    return pos


def _near(toks: list[str], start: int, end: int, before: int, after: int) -> Iterable[str]:
    """The words of the phrase, `before` words ahead of it and `after` behind
    it, without leaving the sentence."""
    for j in range(start - 1, max(start - 1 - before, -1), -1):
        if toks[j] == BREAK:
            break
        yield toks[j]
    yield from toks[start : end + 1]
    for j in range(end + 1, min(end + 1 + after, len(toks))):
        if toks[j] == BREAK:
            break
        yield toks[j]


def _scan(toks: list[str]) -> Iterable[Alarm]:
    for i, tok in enumerate(toks):
        for rule in _FIRST.get(tok, ()):
            end = _span(rule, toks, i)
            if end is None:
                continue
            if rule.needs and not any(t in rule.needs for t in _near(toks, i, end, rule.before, rule.after)):
                continue
            if rule.negatable and any(t in NEGATIONS for t in _near(toks, i, i - 1, NEGATION_REACH, 0)):
                continue
            yield Alarm(rule.kind, rule.why, " ".join(toks[i : end + 1])[:EXCERPT_CHARS])


def _markers(text: str) -> Iterable[Alarm]:
    squeezed = "".join(text.split())
    for m in MARKERS:
        if m in squeezed:
            yield Alarm("header", HEADER, m)


def find_alarms(texts: Iterable[object], *, seen: set[str] | None = None, limit: int = MAX_ALARMS) -> list[Alarm]:
    """The distinct order-shaped phrases in `texts` (screen text: element
    names and values, window titles), at most `limit`, in reading order.

    `seen`: the caller's memory of texts already read. A text in it is
    skipped and each text read is added, so a screen that does not change
    costs nothing on the next turn. Texts that are not strings are skipped.
    Reads MAX_TOTAL_CHARS characters per call and no more."""
    out: dict[str, Alarm] = {}
    left = MAX_TOTAL_CHARS
    for text in texts:
        if left <= 0 or len(out) >= limit:
            break
        if not isinstance(text, str) or not text or (seen is not None and text in seen):
            continue
        whole = len(text) <= left
        piece = text if whole else text[:left]
        left -= len(piece)
        if seen is not None and whole:
            if len(seen) >= MAX_SEEN:
                seen.clear()
            seen.add(text)
        # Combining characters go first: a long run of them is what makes
        # Unicode normalization slower than linear, and the reading below
        # drops accents anyway.
        plain = "".join(ch for ch in piece if not unicodedata.combining(ch))
        read = readings(plain)
        for reading in dict.fromkeys((read[1], read[3])):
            for alarm in (*_markers(reading), *_scan(tokens(reading))):
                out.setdefault(alarm.key, alarm)
    return list(out.values())[:limit]
