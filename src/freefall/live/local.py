"""Local Live backend: speech stays on this Mac.

Cloud Live (Gemini Live, OpenAI Realtime) streams the microphone to a remote
model. This backend does the same job on the machine:

1. energy VAD ends an utterance after `silence_ms` of quiet;
2. the configured speech-to-text model transcribes it (a local model, or
   whatever `--stt` is set to);
3. the planner (`local:` uses the brain's `provider`, or `local:<spec>` /
   `local:<ollama-model>`) reads the transcript and the newest frame and
   writes Freefall command lines;
4. those lines become Live `act` / `say` tool calls, so the existing safety
   gate still runs.

The planner and the speech model can be changed independently.
"""

from __future__ import annotations

import asyncio
import re
from typing import Any, AsyncIterator, Sequence

from ..audio.stt import make_stt
from ..commands import VERB_ALIASES, VERBS
from ..config import split_spec
from ..providers import get_provider
from ..providers.base import Message
from ..types import Frame, ToolSpec
from ..speech_guard import MIN_VOICE_S, PlaybackGate, clean_reply
from .agent import LIVE_PROMPT, voiced
from .base import LiveEvent, Usage, resample_pcm16

LOCAL_PROMPT = (
    "You are Freefall on this Mac. You act. You do not ask what the user wants.\n"
    "Reply with Freefall command lines only, one per line. "
    'Examples: open "Safari"    scroll down    click @"Search"    say "done". '
    'If you only need to answer, write: say "your short answer". '
    "Never write pixel coordinates, JSON, act(...), or a chat reply. "
    "Never write Understood or What would you like me to do. "
    "Never say thanks, thank you, welcome, or you're welcome. "
    "If the user asked you to open, search, fetch, click, or type, the first line must be that action. "
    "Finish the task. Do not stop after a greeting. "
    "If the user speaks Urdu, understand it and answer in Urdu."
)


def planner_spec(model: str, config) -> str:
    """Planner spec for a `local:` Live model name.

    `""` uses the brain's current planner. A bare Ollama tag becomes
    `ollama:<tag>`. A full `vendor:model` spec is kept as-is.
    """
    raw = (model or "").strip()
    if not raw:
        return getattr(config, "provider", "") or "ollama:qwen3-vl:4b-instruct"
    vendor, _ = split_spec(raw)
    # A full planner spec keeps its vendor. A bare Ollama tag such as
    # qwen3-vl:4b-instruct also contains a colon, so only known vendors pass.
    from ..providers import VENDORS

    if vendor in VENDORS:
        return raw
    return f"ollama:{raw}"


def is_local_live(spec: str | None) -> bool:
    vendor, _ = split_spec(spec or "")
    return vendor in {"local", "local-live"}


class LocalLiveBackend:
    max_fps = 0.35
    burst_fps = 0.5
    audio_rate = 16_000
    prefers_crops = False

    def __init__(
        self,
        model: str = "",
        config=None,
        *,
        silence_ms: int = 650,
        stt: Any = None,
        planner: Any = None,
    ):
        self.config = config
        self.model = model or ""
        self.planner_name = planner_spec(self.model, config) if config is not None else (self.model or "local")
        self.name = f"local:{self.planner_name}" if self.planner_name else "local:"
        self.silence_s = max(0.05, silence_ms / 1000)
        self.q: asyncio.Queue[LiveEvent] = asyncio.Queue()
        self.frames_sent = 0
        self.reconnects = 0
        self.system = LOCAL_PROMPT
        self.tools: list[str] = []
        self._stt = stt
        self._planner = planner
        self._frame: Frame | None = None
        self._buf = bytearray()
        self._preroll = bytearray()
        self._speaking = False
        self._quiet_s = 0.0
        self._voiced_s = 0.0
        self._calls = 0
        self._busy = False
        self._pending: bytes | None = None
        self._closed = False
        self._gate = PlaybackGate()

    async def connect(self, system: str, tools: Sequence[ToolSpec]) -> None:
        if system:
            self.system = LOCAL_PROMPT
        lang = getattr(self.config, "stt_language", "") if self.config is not None else ""
        if lang == "ur":
            self.system += "\nThe spoken language is Urdu. Always understand Urdu and answer in Urdu."
        self.tools = [t.name for t in tools]
        if self._stt is None:
            if self.config is None:
                raise RuntimeError("local Live needs a speech-to-text model")
            self._stt = make_stt(self.config.stt, self.config)
        if self._planner is None:
            if self.config is None:
                raise RuntimeError("local Live needs a planner model")
            self._planner = get_provider(self.planner_name, self.config)

    async def send_audio(self, pcm: bytes, rate: int) -> None:
        if self._closed or not pcm:
            return
        if self._gate.blocked():
            return
        chunk = resample_pcm16(pcm, rate, self.audio_rate)
        dur = len(chunk) / 2 / self.audio_rate
        preroll_max = int(self.audio_rate * 2 * 0.35)
        if voiced(chunk, threshold=0.004):
            self._voiced_s += dur
            if not self._speaking:
                # A click or speaker tick is not a person talking.
                if self._voiced_s < MIN_VOICE_S:
                    self._preroll.extend(chunk)
                    if len(self._preroll) > preroll_max:
                        del self._preroll[: len(self._preroll) - preroll_max]
                    return
                self._speaking = True
                self._buf.extend(self._preroll)
                await self.q.put(LiveEvent("activity", active=True))
            self._buf.extend(chunk)
            self._quiet_s = 0.0
            self._preroll.clear()
            return
        self._voiced_s = 0.0
        self._preroll.extend(chunk)
        if len(self._preroll) > preroll_max:
            del self._preroll[: len(self._preroll) - preroll_max]
        if not self._speaking:
            return
        self._buf.extend(chunk)
        self._quiet_s += dur
        if self._quiet_s >= self.silence_s:
            utterance = bytes(self._buf)
            self._buf.clear()
            self._speaking = False
            self._quiet_s = 0.0
            self._voiced_s = 0.0
            await self.q.put(LiveEvent("activity", active=False))
            asyncio.get_running_loop().create_task(self._handle_utterance(utterance))

    async def send_frame(self, frame: Frame, note: str = "") -> bool:
        self._frame = frame
        self.frames_sent += 1
        return True

    async def send_text(self, text: str) -> None:
        text = (text or "").strip()
        if not text or self._gate.ignore_transcript(text):
            return
        await self.q.put(LiveEvent("transcript_in", text=text, final=True))
        if self._busy:
            return
        self._busy = True
        asyncio.get_running_loop().create_task(self._run_text(text))

    async def _run_text(self, text: str) -> None:
        try:
            await self._plan(text)
        finally:
            self._busy = False
            pending, self._pending = self._pending, None
            if pending:
                asyncio.get_running_loop().create_task(self._handle_utterance(pending))

    async def send_tool_result(self, call_id: str, name: str, result: dict) -> None:
        await self.q.put(LiveEvent("usage", usage=Usage()))

    async def events(self) -> AsyncIterator[LiveEvent]:
        while True:
            ev = await self.q.get()
            yield ev
            if ev.kind == "closed":
                return

    async def close(self) -> None:
        self._closed = True
        await self.q.put(LiveEvent("closed"))

    async def _handle_utterance(self, pcm: bytes) -> None:
        if self._busy:
            # Keep the newest leftover utterance instead of dropping the rest of the sentence.
            self._pending = pcm
            return
        self._busy = True
        try:
            try:
                text = (await self._stt.transcribe(pcm, self.audio_rate) or "").strip()
            except Exception as exc:
                await self.q.put(LiveEvent("error", text=f"speech-to-text failed: {exc}"))
                await self.q.put(LiveEvent("turn_complete"))
                return
            if not text or self._gate.ignore_transcript(text):
                await self.q.put(LiveEvent("turn_complete"))
                return
            await self.q.put(LiveEvent("transcript_in", text=text, final=True))
            await self._plan(text)
        finally:
            self._busy = False
            pending, self._pending = self._pending, None
            if pending:
                asyncio.get_running_loop().create_task(self._handle_utterance(pending))

    async def _plan(self, text: str) -> None:
        if await self._instant(text):
            return
        frame = _small_frame(self._frame) if _needs_image(text) else None
        images = [frame] if frame is not None and getattr(self._planner, "supports_images", False) else []
        messages = [
            Message("system", self.system),
            Message("user", f"Task: {text}"),
        ]
        chunks: list[str] = []
        try:
            async for delta in self._planner.stream(messages, images=images, max_tokens=160):
                chunks.append(str(delta))
        except Exception as exc:
            await self.q.put(LiveEvent("error", text=f"planner failed: {exc}"))
            await self.q.put(LiveEvent("turn_complete"))
            return
        reply = "".join(chunks).strip()
        lines = _command_lines(reply)
        if not lines:
            lines = _fallback_lines(text)
        self._calls += 1
        if lines:
            await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}", name="act", args={"lines": lines}))
            spoken = next((ln[4:].strip().strip('"') for ln in lines if ln.startswith("say ")), "")
            if not spoken:
                spoken = self._done_line(text)
            spoken = clean_reply(spoken) or self._done_line(text)
            self._gate.hold(spoken)
            await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}s", name="say", args={"text": spoken}))
            await self.q.put(LiveEvent("transcript_out", text=spoken, final=True))
        elif reply and not _wants_action(text):
            spoken = clean_reply(reply[:240])
            if spoken:
                self._gate.hold(spoken)
                await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}", name="say", args={"text": spoken}))
                await self.q.put(LiveEvent("transcript_out", text=spoken, final=True))
        elif _wants_action(text):
            spoken = self._done_line(text)
            self._gate.hold(spoken)
            await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}", name="say", args={"text": spoken}))
            await self.q.put(LiveEvent("transcript_out", text=spoken, final=True))
        await self.q.put(LiveEvent("turn_complete"))

    async def _instant(self, text: str) -> bool:
        """Simple commands skip the planner, so the reply can start at once."""
        from ..instant import InstantError, match, plan
        from ..quick import answer as quick_answer
        from ..quick import match as quick_match

        if job := quick_match(text):
            self._calls += 1
            reading = asyncio.create_task(quick_answer(job))
            await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}", name="act", args={"lines": list(job.lines)}))
            spoken = clean_reply((await reading) or self._done_line(text)) or self._done_line(text)
            self._gate.hold(spoken)
            await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}s", name="say", args={"text": spoken[:240]}))
            await self.q.put(LiveEvent("transcript_out", text=spoken[:240], final=True))
            await self.q.put(LiveEvent("turn_complete"))
            return True

        intent = match(text)
        if intent is None:
            return False
        if self._frame is None:
            if intent.kind not in ("open", "press", "type"):
                return False
            width = height = 8
        else:
            width, height = self._frame.width, self._frame.height
        try:
            lines = plan(intent, width, height)
        except InstantError:
            return False
        if not lines:
            return False
        self._calls += 1
        await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}", name="act", args={"lines": lines}))
        spoken = clean_reply(self._done_line(text)) or self._done_line(text)
        self._gate.hold(spoken)
        await self.q.put(LiveEvent("tool_call", call_id=f"local_{self._calls}s", name="say", args={"text": spoken}))
        await self.q.put(LiveEvent("transcript_out", text=spoken, final=True))
        await self.q.put(LiveEvent("turn_complete"))
        return True


    def _done_line(self, text: str) -> str:
        from ..audio.tts import wants_urdu

        said = (text or "").strip().lstrip(".,: ").strip()
        lang = getattr(self.config, "stt_language", "") if self.config is not None else ""
        if wants_urdu(lang, said):
            return (f"ہو گیا۔ {said}" if said else "ہو گیا۔")[:240]
        return (f"Done. {said}" if said else "Done.")[:240]


def _needs_image(text: str) -> bool:
    return bool(re.search(r"\b(screen|look|see|click|scroll|button|read|screenshot|what's on|whats on)\b", text or "", re.I))


def _wants_action(text: str) -> bool:
    return bool(
        re.search(
            r"\b(open|close|click|scroll|type|press|search|fetch|get|find|safari|chrome|finder|window|tab)\b",
            text or "",
            re.I,
        )
    )


def _fallback_lines(text: str) -> list[str]:
    from ..quick import match as quick_match

    if job := quick_match(text):
        return list(job.lines)
    if re.search(r"\bsafari\b", text or "", re.I):
        return ['open "Safari"']
    if re.search(r"\bchrome\b", text or "", re.I):
        return ['open "Google Chrome"']
    return []


def _small_frame(frame: Frame | None) -> Frame | None:
    """Keep local vision cheap: a 16 GB Mac swaps if Whisper and a full frame land together."""
    if frame is None:
        return None
    if max(frame.width, frame.height) <= 768:
        return frame
    from dataclasses import replace
    from io import BytesIO

    from PIL import Image

    with Image.open(BytesIO(frame.jpeg)) as im:
        im = im.convert("RGB")
        im.thumbnail((768, 768))
        buf = BytesIO()
        im.save(buf, format="JPEG", quality=70)
        return replace(frame, jpeg=buf.getvalue(), width=im.width, height=im.height)


def _command_lines(reply: str) -> list[str]:
    """Keep Freefall command lines, including @"target" refs the Live resolver fills in."""
    text = reply.strip()
    # Some local models wrap the lines in act(["open safari", "scroll down"]).
    if text.lower().startswith("act(") and text.endswith(")"):
        inner = text[4:-1].strip()
        try:
            import ast

            parsed = ast.literal_eval(inner)
            if isinstance(parsed, (list, tuple)):
                text = "\n".join(str(x) for x in parsed)
        except (ValueError, SyntaxError):
            pass
    lines: list[str] = []
    raw_lines: list[str] = []
    for raw in text.splitlines():
        raw_lines.extend(_split_joined_commands(raw))
    for raw in raw_lines:
        s = raw.strip().lstrip("-*•>`").strip()
        if len(s) >= 2 and s[0] == s[-1] and s[0] in "\"'":
            s = s[1:-1].strip()
        if not s or s.startswith("#"):
            continue
        verb = s.split(None, 1)[0].lower().rstrip(":")
        verb = VERB_ALIASES.get(verb, verb)
        if verb not in VERBS:
            continue
        rest = s.split(None, 1)[1] if " " in s else ""
        if verb == "open" and rest and not (rest.startswith('"') or rest.startswith("'")):
            s = f'open "{rest[:1].upper() + rest[1:]}"'
        lines.append(s if s.lower().startswith(verb) else f"{verb} {rest}".strip())
        if len(lines) >= 12:
            break
    return lines


def _split_joined_commands(raw: str) -> list[str]:
    """qwen sometimes writes two commands on one line: open \"Safari\"    scroll down."""
    text = raw.strip()
    parts = [p.strip() for p in re.split(r"\s{2,}", text) if p.strip()]
    if len(parts) < 2:
        return [raw]
    verbs = []
    for part in parts:
        word = part.split(None, 1)[0].lower().rstrip(":")
        verbs.append(VERB_ALIASES.get(word, word) in VERBS)
    return parts if all(verbs) else [raw]


def create(model: str, config, silence_ms: int = 650, **kw) -> LocalLiveBackend:
    return LocalLiveBackend(model, config, silence_ms=silence_ms, **kw)
