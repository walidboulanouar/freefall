"""Tests for additional Live voice providers, fallbacks, and local realtime endpoints (#2910)."""

from __future__ import annotations

import asyncio
import json

import pytest

from freefall.cli import _key_vendor, _vendor_has_key
from freefall.config import Config
from freefall.live import Usage, fallbacks, make_backend
from freefall.live.openai import OpenAIRealtimeBackend
from freefall.live.xai import XAIRealtimeBackend
from freefall.providers.base import ProviderError
from freefall.safety.egress import check as check_egress
from freefall.safety.egress import is_local
from freefall.types import ToolSpec


class _FakeWS:
    def __init__(self, incoming: list[dict]):
        self._incoming = [json.dumps(m) for m in incoming]
        self.sent: list[dict] = []

    async def send(self, raw: str) -> None:
        self.sent.append(json.loads(raw))

    async def recv(self) -> str:
        if not self._incoming:
            from websockets.exceptions import ConnectionClosed
            from websockets.frames import Close

            raise ConnectionClosed(Close(1000, "done"), None)
        return self._incoming.pop(0)


def test_xai_make_backend_aliases_and_url(monkeypatch):
    monkeypatch.setenv("XAI_API_KEY", "xai-test-key")
    cfg = Config()
    for spec in ("xai:grok-voice-latest", "grok:grok-voice-latest", "grok-realtime:grok-voice-think-fast-1.0"):
        b = make_backend(spec, cfg)
        assert isinstance(b, XAIRealtimeBackend)
        assert b.vendor == "xai"
        assert b.url().startswith("wss://api.x.ai/v1/realtime?model=")


def test_xai_requires_key(monkeypatch):
    monkeypatch.delenv("XAI_API_KEY", raising=False)
    cfg = Config()
    with pytest.raises(ProviderError, match="no xai API key"):
        make_backend("xai:grok-voice-latest", cfg)


def test_xai_session_update_top_level_fields(monkeypatch):
    monkeypatch.setenv("XAI_API_KEY", "xai-test-key")
    cfg = Config()
    b = make_backend("xai:grok-voice-latest", cfg, speak=True)
    tools = [ToolSpec(name="act", description="run", parameters={"type": "object", "properties": {}})]
    msg = b.session_update("You help.", tools)
    session = msg["session"]
    assert msg["type"] == "session.update"
    assert session["instructions"] == "You help."
    assert session["voice"] == "eve"
    assert session["modalities"] == ["audio", "text"]
    assert session["turn_detection"] == {"type": "server_vad", "silence_duration_ms": 300}
    assert session["audio"]["input"]["format"] == {"type": "audio/pcm", "rate": 24000}
    assert session["tools"][0]["name"] == "act"


def test_xai_cumulative_input_transcription_and_events():
    b = XAIRealtimeBackend("grok-voice-latest", api_key="xai-test-key")
    b._ws = _FakeWS(
        [
            {"type": "conversation.item.input_audio_transcription.updated", "transcript": "open"},
            {"type": "conversation.item.input_audio_transcription.updated", "transcript": "open safari"},
            {"type": "conversation.item.input_audio_transcription.updated", "transcript": "open Notes"},
            {"type": "conversation.item.input_audio_transcription.completed", "transcript": "open Notes"},
            {
                "type": "response.output_item.done",
                "item": {
                    "type": "function_call",
                    "status": "completed",
                    "call_id": "c1",
                    "name": "act",
                    "arguments": "{}",
                },
            },
            {"type": "response.done", "response": {"status": "completed"}},
        ]
    )

    async def collect():
        return [ev async for ev in b.events()]

    events = asyncio.run(collect())
    transcripts = [(e.kind, e.text, e.final) for e in events if e.kind == "transcript_in"]
    assert transcripts == [
        ("transcript_in", "open", False),
        ("transcript_in", " safari", False),
        ("transcript_in", "open Notes", False),
        ("transcript_in", "open Notes", True),
    ]
    assert any(e.kind == "tool_call" and e.call_id == "c1" and e.name == "act" for e in events)
    assert any(e.kind == "turn_complete" for e in events)


def test_openai_realtime_compatible_loopback_and_remote(monkeypatch):
    monkeypatch.delenv("OPENAI_COMPATIBLE_API_KEY", raising=False)
    local_cfg = Config(base_urls={"openai-realtime-compatible": "http://127.0.0.1:8080/v1"})
    b = make_backend("openai-realtime-compatible:local-rt", local_cfg)
    assert isinstance(b, OpenAIRealtimeBackend)
    assert b.url() == "ws://127.0.0.1:8080/v1/realtime?model=local-rt"
    assert is_local("live provider", "openai-realtime-compatible:local-rt", local_cfg)
    assert check_egress("live provider", "openai-realtime-compatible:local-rt", local_cfg) == (
        "openai-realtime-compatible:local-rt"
    )

    remote_cfg = Config(base_urls={"openai-realtime-compatible": "https://rt.example.com/v1"})
    assert not is_local("live provider", "openai-realtime-compatible:remote-rt", remote_cfg)
    with pytest.raises(ProviderError, match="no openai-realtime-compatible API key"):
        make_backend("realtime-compatible:remote-rt", remote_cfg)

    monkeypatch.setenv("OPENAI_COMPATIBLE_API_KEY", "sk-rt")
    remote_with_key = Config(
        base_urls={"openai-realtime-compatible": "https://rt.example.com/v1"},
    )
    b_remote = make_backend("realtime-compatible:remote-rt", remote_with_key)
    assert b_remote.url() == "wss://rt.example.com/v1/realtime?model=remote-rt"

    cleartext_cfg = Config(base_urls={"openai-realtime-compatible": "http://rt.example.com/v1"})
    with pytest.raises(ValueError, match="cleartext http://"):
        make_backend("openai-realtime-compatible:remote-rt", cleartext_cfg)


def test_cli_key_vendor_and_fallbacks_and_pricing(monkeypatch):
    monkeypatch.delenv("XAI_API_KEY", raising=False)
    assert _key_vendor("xai:grok-voice-latest") == "xai"
    assert _key_vendor("grok:grok-voice-latest") == "xai"
    assert _key_vendor("grok-realtime:grok-voice-latest") == "xai"
    assert _key_vendor("openai-realtime-compatible:local") is None
    assert _key_vendor("realtime-compatible:local") is None

    cfg = Config()
    assert not _vendor_has_key(cfg, "xai:grok-voice-latest")
    assert _vendor_has_key(cfg, "openai-realtime-compatible:local")

    assert fallbacks("openai-realtime:gpt-realtime") == (
        "openai-realtime:gpt-4o-realtime-preview",
        "openai-realtime:gpt-4o-mini-realtime-preview",
    )
    assert fallbacks("xai:grok-voice-latest") == ("xai:grok-voice-think-fast-1.0",)

    u = Usage(in_text=1_000_000, out_text=1_000_000)
    assert u.cost("gpt-4o-realtime-preview") == pytest.approx(25.0)
    assert u.cost("gpt-4o-mini-realtime-preview") == pytest.approx(3.0)
