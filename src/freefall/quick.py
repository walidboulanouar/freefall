"""Fast actions that skip the local vision planner.

The 4B local model is slow on a 16 GB Mac and often answers instead of
acting. Clear requests such as "fetch a joke from Safari" become command
lines at once: open the page, then read a short result.
"""

from __future__ import annotations

import asyncio
import html
import re
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass

from .commands import MAX_OPEN_CHARS, quote
from .instant import match as instant_match
from .instant import plan as instant_plan

_POLITE = re.compile(
    r"^(?:please\s+|hey\s+freefall[,\s]+|freefall[,\s]+|can you\s+|could you\s+|would you\s+)+",
    re.I,
)
_BROWSERS = {
    "safari": "Safari",
    "chrome": "Google Chrome",
    "google chrome": "Google Chrome",
    "firefox": "Firefox",
    "edge": "Microsoft Edge",
    "brave": "Brave Browser",
    "arc": "Arc",
}
_BROWSER_ALT = "|".join(sorted(_BROWSERS, key=len, reverse=True))
_FILLER = re.compile(r"^(?:a|an|the|some|any|basic|simple|quick|random)\s+", re.I)
_JOKE = re.compile(r"\bjokes?\b", re.I)

_OPEN_AND = re.compile(r"^open\s+(.+?)\s+and\s+(.+)$", re.I)
_SEARCH_IN = re.compile(
    rf"^(?:search|google|look\s+up|look\s+for|find)\s+(?:for\s+)?(.+?)\s+(?:in|on|with)\s+(?:the\s+)?({_BROWSER_ALT})$",
    re.I,
)
_SEARCH_APP = re.compile(
    rf"^(?:search|google)\s+(?:in\s+|on\s+)?(?:the\s+)?({_BROWSER_ALT})\s+for\s+(.+)$",
    re.I,
)
_FETCH_FROM = re.compile(
    rf"^(?:fetch|get|find|bring|show|tell\s+me|give\s+me|read)\s+(?:me\s+)?(.+?)\s+(?:from|in|on)\s+(?:the\s+)?({_BROWSER_ALT})$",
    re.I,
)
_OPEN_SEARCH = re.compile(
    rf"^open\s+(?:the\s+)?({_BROWSER_ALT})\s+and\s+(?:search|google|look\s+up|find|fetch|get)\s+(?:for\s+)?(.+)$",
    re.I,
)
_IN_APP = re.compile(
    rf"^(?:in|on)\s+(?:the\s+)?({_BROWSER_ALT})[,:]?\s+(?:search|google|look\s+up|find|fetch|get)\s+(?:for\s+)?(.+)$",
    re.I,
)


@dataclass(frozen=True)
class Quick:
    lines: tuple[str, ...]
    read: bool = False
    query: str = ""
    app: str = "Safari"


def match(text: str) -> Quick | None:
    """A fast action for `text`, or None to keep the planner path."""
    if not isinstance(text, str):
        return None
    request = _POLITE.sub("", text.strip()).rstrip(" .!").strip()
    if not request or "\n" in request or len(request) > 180:
        return None

    if m := _OPEN_SEARCH.match(request):
        return _search(m.group(2), m.group(1), read=_wants_read(request, m.group(2)))
    if m := _IN_APP.match(request):
        return _search(m.group(2), m.group(1), read=True)
    if m := _SEARCH_APP.match(request):
        return _search(m.group(2), m.group(1), read=True)
    if m := _SEARCH_IN.match(request):
        return _search(m.group(1), m.group(2), read=True)
    if m := _FETCH_FROM.match(request):
        return _search(m.group(1), m.group(2), read=True)
    if m := _OPEN_AND.match(request):
        raw_app = re.sub(r"^(the|my)\s+", "", m.group(1).strip(), flags=re.I)
        app = _BROWSERS.get(raw_app.lower())
        rest = m.group(2).strip()
        if app is None:
            return None
        intent = instant_match(rest)
        if intent is None:
            if re.search(r"\b(search|google|look\s+up|find|fetch|get|joke)\b", rest, re.I):
                if found := _search(rest, app, read=_wants_read(request, rest)):
                    return found
            return None
        try:
            extra = instant_plan(intent, 800, 600)
        except Exception:
            return None
        return Quick(lines=(f"open {quote(app)}", *extra), app=app)
    return None


def _wants_read(request: str, query: str) -> bool:
    return bool(re.search(r"\b(fetch|get|find|bring|show|tell|give|read|joke)\b", request, re.I) or _JOKE.search(query))


def _app_name(raw: str) -> str | None:
    name = re.sub(r"^(the|my)\s+", "", raw.strip(), flags=re.I)
    name = re.sub(r"\s(app|application)$", "", name, flags=re.I).strip()
    if not name or len(name.split()) > 4:
        return None
    return _BROWSERS.get(name.lower(), name[:1].upper() + name[1:])


def _clean_query(raw: str) -> str:
    query = raw.strip().strip("\"'")
    query = re.sub(r"\s+", " ", query)
    while True:
        nxt = _FILLER.sub("", query).strip()
        if nxt == query:
            break
        query = nxt
    return query[:80]


def _search(query: str, browser: str, *, read: bool) -> Quick | None:
    query = _clean_query(query)
    app = _BROWSERS.get(browser.lower())
    if not query or app is None:
        return None
    url = "https://duckduckgo.com/?q=" + urllib.parse.quote_plus(query)
    if len(url) > MAX_OPEN_CHARS:
        return None
    lines = [f"open {quote(app)}", f"open {quote(url)}"]
    if read:
        lines.append("wait 250")
    return Quick(lines=tuple(lines), read=read, query=query, app=app)


async def answer(job: Quick) -> str:
    """A short spoken result after the page is open."""
    if not job.read:
        return ""
    text = await read_result(job.query)
    if text:
        return text[:240]
    return f"Opened {job.app} and searched for {job.query}."


async def read_result(query: str) -> str:
    if _JOKE.search(query):
        joke = await asyncio.to_thread(_fetch_joke)
        if joke:
            return joke
    page = await asyncio.to_thread(_safari_text)
    snippet = _first_useful(page)
    if snippet:
        return snippet
    return await asyncio.to_thread(_search_snippet, query)


def _fetch_joke() -> str:
    req = urllib.request.Request(
        "https://icanhazdadjoke.com/",
        headers={"Accept": "text/plain", "User-Agent": "Freefall"},
    )
    try:
        with urllib.request.urlopen(req, timeout=2.5) as resp:
            return " ".join(resp.read().decode("utf-8", "replace").split())
    except (urllib.error.URLError, TimeoutError, OSError):
        return ""


def _safari_text() -> str:
    script = (
        'tell application "Safari"\n'
        "if (count of windows) is 0 then return \"\"\n"
        'return do JavaScript "document.body && document.body.innerText" in current tab of front window\n'
        "end tell"
    )
    try:
        import subprocess

        out = subprocess.run(
            ["osascript", "-e", script],
            capture_output=True,
            text=True,
            timeout=1.6,
        )
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return out.stdout if out.returncode == 0 else ""


def _search_snippet(query: str) -> str:
    url = "https://lite.duckduckgo.com/lite/?q=" + urllib.parse.quote_plus(query)
    req = urllib.request.Request(url, headers={"User-Agent": "Freefall"})
    try:
        with urllib.request.urlopen(req, timeout=2.5) as resp:
            raw = resp.read().decode("utf-8", "replace")
    except (urllib.error.URLError, TimeoutError, OSError):
        return ""
    text = html.unescape(re.sub(r"<[^>]+>", " ", raw))
    return _first_useful(text)


def _first_useful(text: str) -> str:
    lines = [" ".join(line.split()) for line in (text or "").splitlines()]
    skip = re.compile(r"^(duckduckgo|google|search|safari|privacy|settings|images|videos)\b", re.I)
    for line in lines:
        if len(line) < 24 or skip.match(line):
            continue
        return line[:240]
    blob = " ".join((text or "").split())
    return blob[:240] if len(blob) >= 24 else ""
