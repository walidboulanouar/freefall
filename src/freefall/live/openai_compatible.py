"""OpenAI-compatible Realtime WebSocket backend for local servers and proxies.

Works with any server implementing the OpenAI Realtime WebSocket protocol
(`/v1/realtime?model=...`), such as local voice gateways or hosted proxies.
API keys are optional so loopback servers work without `OPENAI_COMPATIBLE_API_KEY`.
Accepts both GA (`response.output_item.done`) and legacy/proxy
(`response.function_call_arguments.done`) function-call events and
deduplicates by `call_id` so servers that emit both only run each call once.
"""

from __future__ import annotations

from collections import deque
from typing import Any, Sequence

from ..types import ToolSpec
from .base import LiveEvent
from .openai import OpenAIRealtimeBackend

DEFAULT_MODEL = "default"
DEFAULT_BASE_URL = "http://localhost:8000/v1"
_SEEN_CALL_LIMIT = 256


class OpenAICompatibleRealtimeBackend(OpenAIRealtimeBackend):
    vendor = "openai-compatible"
    require_key = False
    accepts_frames = True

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
        self.name = f"openai-compatible:{self.model}"
        self._seen_calls: deque[str] = deque(maxlen=_SEEN_CALL_LIMIT)
        self._seen_call_set: set[str] = set()

    async def connect(self, system: str, tools: Sequence[ToolSpec]) -> None:
        self._seen_calls.clear()
        self._seen_call_set.clear()
        await super().connect(system, tools)

    def _record_call(self, call_id: str) -> bool:
        if not call_id:
            return True
        if call_id in self._seen_call_set:
            return False
        if len(self._seen_calls) == self._seen_calls.maxlen:
            self._seen_call_set.discard(self._seen_calls.popleft())
        self._seen_calls.append(call_id)
        self._seen_call_set.add(call_id)
        return True

    def _map_event(self, ev: dict[str, Any]) -> list[LiveEvent]:
        kind = ev.get("type", "")
        if kind in ("response.output_item.done", "response.function_call_arguments.done"):
            parsed = self._parse_tool_call(ev, kind)
            if parsed is None or not self._record_call(parsed.call_id):
                return []
            return [parsed]
        return super()._map_event(ev)


def create(model: str, config, **kw) -> OpenAICompatibleRealtimeBackend:
    return OpenAICompatibleRealtimeBackend(
        model or DEFAULT_MODEL,
        api_key=config.api_key("openai-compatible"),
        base_url=config.base_url("openai-compatible") or DEFAULT_BASE_URL,
        **kw,
    )
