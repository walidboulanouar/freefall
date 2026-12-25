"""Accessibility element tables from the client (`ax.elements`, PROTOCOL.md).

The client reads the target app's accessibility tree into a numbered table
(id, role, name, value, enabled, rect in the frame's pixels) and pushes it
when it changes. The planner gets it next to the screenshot and may act on an
element by id (`press #12`, `type #7 "Jev"`, `focus #3`) instead of guessing
pixels. The client re-reads the element before acting and refuses with
`stale_target` when its role, name or frame changed since the table.

Privacy: tables are accepted only from a client that limits capture and input
to one target app; the client reads only that app's process. Elements whose
centre is outside the frame are dropped here as well, so nothing the
screenshot does not show reaches a model through the table.
"""

from __future__ import annotations

import asyncio
import time
import unicodedata
from collections.abc import Iterator
from dataclasses import dataclass, field
from typing import Any

from .commands import element_name, element_role, quote

# Password field roles (macOS AXSecureTextField; "password" from the Windows
# and Linux clients; AT-SPI's own name, password text).
SECURE_ROLES = {"AXSecureTextField", "password text", "password"}
MAX_ELEMENTS = 150  # what the prompt may carry; the client sends at most this many
MAX_WIRE_ELEMENTS = 300  # a table longer than this is refused outright
MAX_TEXT = 200
PROMPT_VALUE_CHARS = 60
# help: the AX help text (tooltip); ancestor: the nearest named ancestor of an
# element without a name of its own; dialog: the title and text of the dialog,
# sheet or alert around it. The safety gate reads all three.
TEXT_KEYS = ("title", "label", "placeholder", "id", "value", "help", "ancestor", "dialog")
# A filled card, code, identity or recovery field is a plain text field, so
# the secure-role rule above does not cover it. Its name and frame stay, so
# the model can still act on it and the gate can still ask, but its value
# never reaches the planner prompt, the state text or a Live choice.
#
# Only the element's own name counts (title, label, placeholder, id), or
# its ancestor when it has no name of its own. Help and dialog text never
# count: one payment sheet must not hide every field in it. Phrases match
# squashed (case, spaces and punctuation ignored), so "Card number",
# "cardNumber" and "card-number" read alike, but a phrase that merely
# neighbours the field ("Name on credit card", "API key name", "Access
# token expiry") keeps its value: those stems must end the name.
SENSITIVE_VALUE_PHRASES = (
    "cardnumber",
    "securitycode",
    "verificationcode",
    "onetimecode",
    "authenticationcode",
    "socialsecurity",
    "routingnumber",
    "sortcode",
    "seedphrase",
    "recoveryphrase",
    "privatekey",
    "secretkey",
    "medicalrecordnumber",
    "insuranceid",
    "accountnumber",
)
# Stems that count only at the end of the name, so "Credit card nickname"
# and "Passport number expiry" keep their ordinary values.
SENSITIVE_VALUE_ENDINGS = (
    "creditcard",
    "debitcard",
    "apikey",
    "accesstoken",
    "passportnumber",
)
SENSITIVE_VALUE_WORDS = {"otp", "ssn", "cvv", "cvc", "cvv2", "cvc2", "iban", "authenticator", "2fa", "dob"}
# A long number in a field named as an ordinary number is that number, not
# a card, whatever its check digit says.
ORDINARY_NUMBER_WORDS = {
    "order",
    "tracking",
    "phone",
    "imei",
    "barcode",
    "isbn",
    "ean",
    "timestamp",
    "serial",
    "reference",
    "invoice",
    "confirmation",
    "booking",
}
_OWN_NAME_KEYS = ("title", "label", "placeholder", "id")


def _squash(text: object) -> str:
    return "".join(ch.lower() for ch in text if ch.isalnum()) if isinstance(text, str) else ""


def _words(name: str) -> list[str]:
    """Name tokens: split on punctuation and camelCase humps, lowercased.
    A list, not a set, so "PIN PIN PIN" counts three in both brains."""
    words, cur = [], ""
    for ch in name:
        if not ch.isalnum():
            if cur:
                words.append(cur.lower())
                cur = ""
        elif cur and cur[-1].islower() and ch.isupper():
            words.append(cur.lower())
            cur = ch
        else:
            cur += ch
    if cur:
        words.append(cur.lower())
    return words


def _luhn(digits: str) -> bool:
    total = 0
    for i, ch in enumerate(reversed(digits)):
        d = int(ch)
        if i % 2:
            d = d * 2 - 9 if d > 4 else d * 2
        total += d
    return total % 10 == 0


def _card_brand(digits: str) -> bool:
    """A known card brand's IIN prefix at that brand's length. Luhn alone
    passes about one in ten long numbers (order ids, timestamps, IMEIs),
    so the shape rule needs the prefix too."""
    n = len(digits)
    p2, p3, p4, p6 = int(digits[:2]), int(digits[:3]), int(digits[:4]), int(digits[:6])
    return (
        (digits[0] == "4" and n in (13, 16, 19))  # Visa
        or (51 <= p2 <= 55 or 2221 <= p4 <= 2720)
        and n == 16  # Mastercard
        or p2 in (34, 37)
        and n == 15  # Amex
        or (p4 == 6011 or p2 == 65 or 644 <= p3 <= 649 or 622126 <= p6 <= 622925)
        and n in (16, 19)  # Discover
        or (300 <= p3 <= 305 or p2 in (36, 38, 39))
        and n in (14, 16)  # Diners
        or p2 == 35
        and 16 <= n <= 19  # JCB (a 15-digit IMEI starting 35 stays)
        or p2 == 62
        and 16 <= n <= 19  # UnionPay
        or p4 in (5018, 5019, 5020, 5038, 5893, 6304, 6759, 6761, 6762, 6763)
        and 13 <= n <= 19  # Maestro and Dankort (5019)
        or 2200 <= p4 <= 2204
        and n == 16  # Mir
        or (p2 in (60, 65, 81, 82) or p3 == 508)
        and n == 16  # RuPay
        or (506099 <= p6 <= 506198 or 650002 <= p6 <= 650027)
        and n in (16, 19)  # Verve
        or p4 == 9792
        and n == 16  # Troy
        or p6
        in (
            401178,
            401179,
            431274,
            438935,
            451416,
            457393,
            457631,
            457632,
            504175,
            627780,
            636297,
            636368,
        )
        and n == 16  # Elo
        or (506699 <= p6 <= 506778 or 509000 <= p6 <= 509999)
        and n == 16  # Elo
        or (650031 <= p6 <= 650051 or 650405 <= p6 <= 650439 or 650485 <= p6 <= 650598)
        and n == 16  # Elo
        or (650700 <= p6 <= 650727 or 650901 <= p6 <= 650920)
        and n == 16  # Elo
        or (651652 <= p6 <= 651679 or 655000 <= p6 <= 655019 or 655021 <= p6 <= 655058)
        and n == 16  # Elo
        or (p6 == 606282 or p4 == 3841)
        and n in (16, 19)  # Hipercard (384100, 384140, 384160 start 3841)
    )


def _card_shaped(value: str) -> bool:
    digits = "".join(ch for ch in value if ch.isdigit())
    return (
        13 <= len(digits) <= 19 and all(ch in "0123456789 -" for ch in value) and _card_brand(digits) and _luhn(digits)
    )


def _ssn_shaped(value: str) -> bool:
    parts = value.split("-")
    return len(parts) == 3 and [len(p) for p in parts] == [3, 2, 4] and all(p.isascii() and p.isdigit() for p in parts)


def _iban_shaped(value: str) -> bool:
    """ISO 13616: country, check digits, and the mod-97 test. Printed
    IBANs group by four; any other spacing is free text ("TV 55 inch
    samsung", "CA 94105 San Francisco"), not an IBAN."""
    groups = value.split(" ")
    if len(groups) > 1 and (not all(len(g) == 4 for g in groups[:-1]) or not 1 <= len(groups[-1]) <= 4):
        return False
    compact = "".join(groups).upper()
    if not (
        compact.isascii()
        and compact.isalnum()
        and 15 <= len(compact) <= 34
        and compact[:2].isalpha()
        and compact[2:4].isdigit()
    ):
        return False
    rearranged = compact[4:] + compact[:4]
    remainder = 0
    for ch in rearranged:
        n = int(ch) if ch.isdigit() else ord(ch) - 55  # A=10 .. Z=35
        remainder = (remainder * (10 if n < 10 else 100) + n) % 97
    return remainder == 1


def _name_is_sensitive(words: list[str], squashed: str, value: str) -> bool:
    if set(words) & SENSITIVE_VALUE_WORDS:
        return True
    if any(phrase in squashed for phrase in SENSITIVE_VALUE_PHRASES):
        return True
    if any(
        squashed.endswith(ending) and not squashed.removesuffix(ending).endswith("nameon")
        for ending in SENSITIVE_VALUE_ENDINGS
    ):
        return True
    pairs = list(zip(words, words[1:]))
    if any(
        pair in pairs for pair in (("tax", "id"), ("national", "insurance"), ("date", "of"), ("two", "factor"))
    ) and not (("date", "of") in pairs and "birth" not in words):
        return True
    if "license" in words and ("driver" in words or "drivers" in words or "driving" in words):
        return True
    # A seed phrase field, not the keyboard sense of mnemonic ("Alt+F").
    if "mnemonic" in words and len(value.split()) >= 3:
        return True
    digits = value.replace(" ", "").replace("-", "")
    short_code = digits.isascii() and digits.isdigit() and 4 <= len(digits) <= 8
    # A PIN field holding digits, not "Pin to top", "Pin name" or a map pin.
    if short_code and words in (["pin"], ["pin", "code"], ["pin", "number"], ["enter", "pin"], ["your", "pin"]):
        return True
    # A bare "Code" or "Enter the 6-digit code we sent you" holding a short
    # numeric code, not a promo, coupon, area or postal code.
    if (
        short_code
        and "code" in words
        and not set(words) & {"promo", "coupon", "area", "postal", "zip", "country", "discount"}
    ):
        return True
    return False


def sensitive_value(el: dict) -> bool:
    """True when `el`'s value is a filled secret a plain field is holding."""
    value = el.get("value")
    if not isinstance(value, str) or not value.strip():
        return False
    value = value.strip()
    own_names = [el[k] for k in _OWN_NAME_KEYS if isinstance(el.get(k), str) and el[k].strip()]
    names = own_names
    if not names and isinstance(el.get("ancestor"), str) and el["ancestor"].strip():
        names = [el["ancestor"]]
    named = [(_words(name), _squash(name)) for name in names]
    if _ssn_shaped(value) or _iban_shaped(value):
        return True
    # The ordinary-number skip reads only the element's own name: a
    # section heading like "Booking details" must not turn the card
    # rule off for every unnamed field under it.
    ordinary = any(set(_words(name)) & ORDINARY_NUMBER_WORDS for name in own_names)
    if not ordinary and _card_shaped(value):
        return True
    return any(_name_is_sensitive(words, squashed, value) for words, squashed in named)


def without_sensitive_value(el: dict) -> dict:
    """`el` with a sensitive filled value dropped, name and frame kept.
    A secure-role element loses every text key, as in the table: an
    `ax.query` result must not carry a password value to Live matching
    just because a client sent one."""
    if el.get("role") in SECURE_ROLES:
        return {k: v for k, v in el.items() if k not in TEXT_KEYS}
    if sensitive_value(el):
        return {k: v for k, v in el.items() if k != "value"}
    return dict(el)


# layer: the open menu, popover, sheet or dialog an element sits in. The
# client lists those elements first; the prompt marks them, so the model
# targets what is on top instead of a control behind it with the same name.
LAYERS = ("menu", "popover", "sheet", "dialog")
ACTIONABLE = {
    "AXButton",
    "AXCheckBox",
    "AXRadioButton",
    "AXMenuItem",
    "AXMenuButton",
    "AXPopUpButton",
    "AXLink",
    "AXDisclosureTriangle",
    "AXTab",
    "AXTextField",
    "AXSecureTextField",
    "AXTextArea",
    "AXSearchField",
    "AXComboBox",
    "AXCell",
    "AXRow",
    "AXSlider",
    "AXIncrementor",
    "AXColorWell",
    # The controls the Rust clients (Windows, Linux) report, as in
    # clients/core/src/privacy.rs CONTROLS ("document" and "terminal" left
    # out: a whole page and a shell are not one control to press again).
    "button",
    "field",
    "link",
    "tab",
    "menuitem",
    "cell",
    "row",
    "checkbox",
    "radio",
    "combobox",
    "slider",
}


def _printable_chars(text: str) -> Iterator[str]:
    for ch in text:
        if ch.isprintable():
            yield ch
        elif unicodedata.category(ch) != "Cf":
            yield " "


def _clean_text(v: Any) -> str | None:
    """One line of printable text, capped; None when empty or not a string.
    Format characters (zero-width space and joiners, soft hyphen, direction
    marks) are dropped rather than spaced, so "Se\u200bnd" reads as Send for
    the safety gate instead of "Se nd"."""
    if not isinstance(v, str):
        return None
    # Format characters are never printable. A printable label still needs
    # its spaces collapsed before applying the length cap.
    if not v.isprintable():
        v = "".join(_printable_chars(v))
    return " ".join(v.split())[:MAX_TEXT] or None


def _int(v: Any) -> int | None:
    return v if type(v) is int and -(2**31) <= v < 2**31 else None


@dataclass
class ElementTable:
    table: str  # the client's id for this table; element commands carry it back
    frame_seq: int
    width: int  # the frame size the rects are in
    height: int
    elements: dict[int, dict]
    truncated: bool = False
    t: float = field(default_factory=time.monotonic)

    def get(self, n: int) -> dict | None:
        return self.elements.get(n)

    def __len__(self) -> int:
        return len(self.elements)

    def fits(self, width: int, height: int) -> bool:
        return (self.width, self.height) == (width, height)

    def lines(self, space: str = "pixels", limit: int = MAX_ELEMENTS) -> list[str]:
        """Compact prompt lines: `#2 button "Search" @734,144`.

        The point is the element's centre in the coordinate space the model
        writes (pixels or the 0-1000 grid), so it can match ids to the image.
        """
        out = []
        for n, el in list(self.elements.items())[:limit]:
            cx, cy = el["x"] + el["w"] // 2, el["y"] + el["h"] // 2
            if space == "norm1000":
                cx, cy = round(cx * 1000 / max(1, self.width)), round(cy * 1000 / max(1, self.height))
            name = element_name(el)
            line = f"#{n} {element_role(el)}"
            if name:
                line += " " + quote(name[:PROMPT_VALUE_CHARS])
            value = el.get("value")
            if value and value != name:
                line += " = " + quote(value[:PROMPT_VALUE_CHARS])
            if el.get("enabled") is False:
                line += " (disabled)"
            if el.get("layer"):
                line += f" (in open {el['layer']})"
            out.append(f"{line} @{cx},{cy}")
        return out

    def state_text(self, limit: int = 40) -> str:
        """Names and values for a decision question ("App state ...")."""
        parts = []
        for el in list(self.elements.values())[:limit]:
            name, value = element_name(el), el.get("value")
            if not (name or value):
                continue
            s = f"{element_role(el)} {quote(name[:40])}" if name else element_role(el)
            if value and value != name:
                s += f" = {quote(value[:PROMPT_VALUE_CHARS])}"
            parts.append(s)
        return "; ".join(parts)


def parse_table(data: dict) -> ElementTable:
    """Validate an `ax.elements` payload. Raises ValueError when malformed.

    Keeps elements whose centre lies inside the frame and caps the table at
    MAX_ELEMENTS in the client's order (actionable and enabled first).
    """
    table, seq, frame, els = data.get("table"), data.get("frame_seq"), data.get("frame"), data.get("elements")
    if not (isinstance(table, str) and 0 < len(table) <= 64 and table.isprintable()):
        raise ValueError("invalid element table id")
    if _int(seq) is None or seq < 0:
        raise ValueError("invalid element table frame_seq")
    if not (isinstance(frame, list) and len(frame) == 2 and all(_int(v) is not None and v > 0 for v in frame)):
        raise ValueError("invalid element table frame size")
    if not isinstance(els, list) or len(els) > MAX_WIRE_ELEMENTS:
        raise ValueError("invalid or oversized element list")
    w, h = frame
    out: dict[int, dict] = {}
    seen: set[int] = set()
    for e in els:
        if not isinstance(e, dict):
            raise ValueError("invalid element")
        n, role = _int(e.get("n")), _clean_text(e.get("role"))
        box = [_int(e.get(k)) for k in ("x", "y", "w", "h")]
        if n is None or n < 1 or role is None or None in box or n in seen:
            raise ValueError("invalid element")
        seen.add(n)
        x, y, ew, eh = box
        if ew <= 0 or eh <= 0 or not (0 <= x + ew // 2 < w and 0 <= y + eh // 2 < h):
            continue  # not on the frame: the model cannot see it, so it does not get it
        el: dict[str, Any] = {"role": role[:64], "x": x, "y": y, "w": ew, "h": eh}
        # A password field is listed by role and frame only, so the gate can
        # name it; whatever text a client sent with it is dropped.
        for k in () if role in SECURE_ROLES else TEXT_KEYS:
            v = _clean_text(e.get(k))
            if v:
                el[k] = v
        el = without_sensitive_value(el)
        if e.get("enabled") is False:
            el["enabled"] = False
        if e.get("layer") in LAYERS:
            el["layer"] = e["layer"]
        out[n] = el
        if len(out) >= MAX_ELEMENTS:
            break
    capped = len(out) >= MAX_ELEMENTS and len(els) > len(out)
    return ElementTable(table, seq, w, h, out, truncated=data.get("truncated") is True or capped)


class ElementStore:
    """The newest table from the client, and a way to wait for one that
    matches a frame (the client reads AX right after it sends the frame)."""

    def __init__(self) -> None:
        self.latest: ElementTable | None = None
        self._changed = asyncio.Event()  # frame updates, including unchanged tables
        self._replaced = asyncio.Event()  # Live lookups wait for new contents only
        self.received = 0

    def put(self, table: ElementTable) -> None:
        self.latest = table
        self.received += 1
        self._changed.set()
        self._replaced.set()

    def receive(self, data: dict) -> None:
        """An `ax.elements` payload: a full table, or `unchanged: true` saying
        the table it names still holds for a newer frame."""
        if data.get("unchanged") is True:
            t, seq, frame = self.latest, data.get("frame_seq"), data.get("frame")
            if (
                t is not None
                and data.get("table") == t.table
                and _int(seq) is not None
                and frame == [t.width, t.height]
            ):
                t.frame_seq = max(t.frame_seq, seq)
                self.received += 1
                self._changed.set()
            return
        self.put(parse_table(data))

    def clear(self) -> None:
        self.latest = None

    def for_frame(self, width: int, height: int) -> ElementTable | None:
        t = self.latest
        return t if t is not None and t.fits(width, height) else None

    async def next_table(self, previous: ElementTable | None) -> ElementTable:
        """Wait for new contents. An `unchanged` update only advances frame_seq."""
        while self.latest is None or self.latest is previous:
            self._replaced.clear()
            await self._replaced.wait()
        return self.latest

    async def wait_for(self, seq: int, width: int, height: int, timeout: float = 0.3) -> ElementTable | None:
        """The newest table for this frame size, waiting (bounded) for one
        read at or after frame `seq` when the newest is older."""
        loop = asyncio.get_running_loop()
        end = loop.time() + timeout
        while True:
            t = self.latest
            if t is not None and t.frame_seq >= seq:
                break
            left = end - loop.time()
            if left <= 0 or self.received == 0:
                break
            self._changed.clear()
            try:
                async with asyncio.timeout(left):  # not wait_for: see tests/test_no_wait_for.py
                    await self._changed.wait()
            except TimeoutError:
                break
        return self.for_frame(width, height)
