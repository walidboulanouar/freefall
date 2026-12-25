"""xAI Grok Voice Agent realtime backend (grok-voice-latest).

Uses the OpenAI Realtime-compatible WebSocket protocol at
wss://api.x.ai/v1/realtime with Authorization: Bearer $XAI_API_KEY.
"""

from __future__ import annotations

from typing import Any, Sequence

from ..types import ToolSpec
from .openai import OpenAIRealtimeBackend

DEFAULT_MODEL = "grok-voice-latest"
DEFAULT_BASE_URL = "https://api.x.ai/v1"


class XAIRealtimeBackend(OpenAIRealtimeBackend):
    """xAI Grok Voice Agent over WebSocket."""

    vendor = "xai"

    def __init__(
        self,
        model: str = DEFAULT_MODEL,
        *,
        api_key: str | None,
        base_url: str = DEFAULT_BASE_URL,
        silence_ms: int = 300,
        speak: bool = False,
        transcribe: str | None = None,
        voice: str = "eve",
    ):
        super().__init__(
            model,
            api_key=api_key,
            base_url=base_url,
            silence_ms=silence_ms,
            speak=speak,
            transcribe=transcribe,
            vendor="xai",
        )
        self.name = f"xai:{self.model}"
        self.voice = voice

    def session_update(self, system: str, tools: Sequence[ToolSpec]) -> dict:
        session: dict[str, Any] = {
            "instructions": system,
            "voice": self.voice,
            "modalities": ["audio", "text"] if self.speak else ["text"],
            "turn_detection": {
                "type": "server_vad",
                "silence_duration_ms": self.silence_ms,
            },
            "audio": {
                "input": {"format": {"type": "audio/pcm", "rate": 24000}},
            },
        }
        if tools:
            session["tools"] = [
                {"type": "function", "name": t.name, "description": t.description, "parameters": t.parameters}
                for t in tools
            ]
            session["tool_choice"] = "auto"
        return {"type": "session.update", "session": session}


def create(model: str, config, **kw) -> XAIRealtimeBackend:
    return XAIRealtimeBackend(
        model or DEFAULT_MODEL,
        api_key=config.api_key("xai"),
        base_url=config.base_url("xai") or DEFAULT_BASE_URL,
        **kw,
    )
