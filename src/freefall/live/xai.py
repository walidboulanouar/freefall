"""xAI Grok Voice Agent Realtime backend (grok-voice-latest).

Connects to xAI's Grok Voice Agent Realtime WebSocket API
(`wss://api.x.ai/v1/realtime?model=...`) with `Authorization: Bearer $XAI_API_KEY`.
The protocol follows the OpenAI Realtime event shape with three differences
handled here:

- `session.update` places `instructions`, `voice`, and `turn_detection` at the
  top level of `session` alongside `audio.input` / `audio.output` PCM formats.
- Input audio transcription arrives as cumulative
  `conversation.item.input_audio_transcription.updated` snapshots (which may
  revise earlier words) plus `.completed`.
- The voice agent API does not accept image frames (`accepts_frames = False`),
  so Freefall's `find`, `act`, `check`, `draw`, and `task` tools still read the
  screen through accessibility, the grounder, and the planner.

Tested offline against mocked WebSockets (no xAI API key was used).
"""

from __future__ import annotations

from typing import Any, Sequence

from ..types import Frame, ToolSpec
from .base import LiveEvent
from .openai import OpenAIRealtimeBackend

DEFAULT_MODEL = "grok-voice-latest"
DEFAULT_BASE_URL = "https://api.x.ai/v1"
DEFAULT_VOICE = "eve"


class XAIRealtimeBackend(OpenAIRealtimeBackend):
    max_fps = 0.0
    accepts_frames = False
    audio_rate = 24_000
    prefers_crops = False
    vendor = "xai"
    function_call_event = "response.function_call_arguments.done"

    def __init__(
        self,
        model: str = DEFAULT_MODEL,
        *,
        api_key: str | None = None,
        base_url: str = DEFAULT_BASE_URL,
        silence_ms: int = 300,
        speak: bool = False,
        voice: str | None = None,
        transcribe: str | None = None,
    ):
        super().__init__(
            model or DEFAULT_MODEL,
            api_key=api_key,
            base_url=base_url,
            silence_ms=silence_ms,
            speak=speak,
            voice=voice,
            transcribe=transcribe,
        )
        self.name = f"xai:{self.model}"

    def session_update(self, system: str, tools: Sequence[ToolSpec]) -> dict:
        session: dict[str, Any] = {
            "instructions": system,
            "voice": self.voice or DEFAULT_VOICE,
            "turn_detection": {"type": "server_vad", "silence_duration_ms": self.silence_ms},
            "audio": {
                "input": {"format": {"type": "audio/pcm", "rate": 24000}},
                "output": {"format": {"type": "audio/pcm", "rate": 24000}},
            },
        }
        if tools:
            session["tools"] = [
                {"type": "function", "name": t.name, "description": t.description, "parameters": t.parameters}
                for t in tools
            ]
        return {"type": "session.update", "session": session}

    async def send_frame(self, frame: Frame, note: str = "") -> bool:
        return False

    def _map_event(self, ev: dict[str, Any]) -> list[LiveEvent]:
        if ev.get("type") == "conversation.item.input_audio_transcription.updated":
            transcript = ev.get("transcript", "")
            return [LiveEvent("transcript_in", text=transcript, final=False, replace=True)] if transcript else []
        return super()._map_event(ev)


def create(model: str, config, **kw) -> XAIRealtimeBackend:
    return XAIRealtimeBackend(
        model or DEFAULT_MODEL,
        api_key=config.api_key("xai"),
        base_url=config.base_url("xai") or DEFAULT_BASE_URL,
        **kw,
    )
