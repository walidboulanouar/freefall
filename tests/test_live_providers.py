"""Offline tests for multi-provider Live voice backends (issue #2910)."""

from __future__ import annotations

import asyncio
import base64
import json
from unittest.mock import AsyncMock, Mock

import pytest
from websockets.exceptions import ConnectionClosed
from websockets.frames import Close

from freefall import cli
from freefall.config import Config, load_config
from freefall.live import PER_MINUTE, TOOLS, fallbacks, make_backend
from freefall.live.agent import LiveAgent
from freefall.live.base import LiveEvent, Usage, realtime_ws_url, ws_ssl
from freefall.live.gemini import GeminiLiveBackend
from freefall.live.openai import OpenAIRealtimeBackend
from freefall.live.openai_compatible import OpenAICompatibleRealtimeBackend
from freefall.live.xai import XAIRealtimeBackend
from freefall.providers.gemini_live import LiveSessionConfig, build_setup_message
from freefall.redact import MARK, redact
from freefall.safety import egress
from freefall.server.session import Session
from freefall.types import Frame


def _dummy_ws(messages):
    return Mock(send=AsyncMock(), recv=AsyncMock(side_effect=messages))


def _mock_connect(monkeypatch, module_path: str, ws):
    captured = {}
    cm = AsyncMock()
    cm.__aenter__.return_value = ws
    cm.__aexit__.return_value = None

    def fake_connect(url, **kw):
        captured["url"] = url
        captured["kw"] = kw
        return cm

    monkeypatch.setattr(module_path, fake_connect)
    return captured


def test_realtime_ws_url_and_ssl_helper():
    assert realtime_ws_url("https://api.openai.com/v1", "gpt-realtime-2.1") == (
        "wss://api.openai.com/v1/realtime?model=gpt-realtime-2.1"
    )
    assert realtime_ws_url("http://localhost:8000/v1/", "local-model") == (
        "ws://localhost:8000/v1/realtime?model=local-model"
    )
    assert realtime_ws_url("wss://proxy.example/v1/realtime", "m") == "wss://proxy.example/v1/realtime?model=m"
    assert realtime_ws_url("https://proxy.example/v1?tier=fast", "m") == (
        "wss://proxy.example/v1/realtime?tier=fast&model=m"
    )
    assert ws_ssl("wss://api.openai.com/v1/realtime") is not None
    assert ws_ssl("ws://localhost:8000/v1/realtime") is None


@pytest.mark.parametrize(
    "spec, expected_cls, env_name",
    [
        ("gemini-live:gemini-live-1", GeminiLiveBackend, "GEMINI_API_KEY"),
        ("openai-realtime:gpt-realtime-2.1", OpenAIRealtimeBackend, "OPENAI_API_KEY"),
        ("xai:grok-voice-latest", XAIRealtimeBackend, "XAI_API_KEY"),
        ("grok:grok-voice-3.0", XAIRealtimeBackend, "XAI_API_KEY"),
        ("openai-compatible:local-voice", OpenAICompatibleRealtimeBackend, None),
        ("openai-realtime-compatible:local-voice", OpenAICompatibleRealtimeBackend, None),
    ],
)
def test_session_live_start_forwards_speak_and_voice(monkeypatch, spec, expected_cls, env_name):
    if env_name:
        monkeypatch.setenv(env_name, "test-val-" + "z" * 16)
    seen = {}

    def spy_make_backend(candidate, cfg, **kw):
        backend = make_backend(candidate, cfg, **kw)
        assert isinstance(backend, expected_cls)
        seen.update(kw)
        seen["backend"] = backend
        backend.connect = AsyncMock()
        backend.events = lambda: _empty_events()
        backend.close = AsyncMock()
        return backend

    async def _empty_events():
        if False:
            yield LiveEvent("closed")

    monkeypatch.setattr("freefall.live.make_backend", spy_make_backend)

    async def run():
        cfg = Config(provider="fake:demo", decider="local", grounder="", live_provider=spec, live_voice="alloy")
        s = Session(cfg)
        s.emit = AsyncMock()
        await s.live_start(speak=True)
        await s.live_stop()

    asyncio.run(run())
    assert seen["speak"] is True
    assert seen["voice"] == "alloy"


def test_openai_audio_output_voice_aliases_close_and_fallback(monkeypatch):
    b = OpenAIRealtimeBackend("gpt-realtime-2.1", api_key="k-" + "1" * 16, speak=True, voice="marin")
    s = b.session_update("sys", TOOLS)["session"]
    assert s["output_modalities"] == ["audio"]
    assert s["audio"]["output"] == {"format": {"type": "audio/pcm", "rate": 24000}, "voice": "marin"}

    quiet = OpenAIRealtimeBackend("gpt-realtime-2.1", api_key="k-" + "1" * 16, speak=False, voice="marin")
    qs = quiet.session_update("sys", TOOLS)["session"]
    assert qs["output_modalities"] == ["text"]
    assert "output" not in qs["audio"]

    # http:// base_url omits ssl= for websockets.connect
    ws = _dummy_ws([])
    cap = _mock_connect(monkeypatch, "freefall.live.openai.connect", ws)
    local = OpenAIRealtimeBackend("m", api_key="k-" + "1" * 16, base_url="http://127.0.0.1:9999/v1")
    asyncio.run(local.connect("sys", []))
    assert cap["url"] == "ws://127.0.0.1:9999/v1/realtime?model=m"
    assert "ssl" not in cap["kw"]

    # https:// base_url attaches an SSLContext
    ws_tls = _dummy_ws([])
    cap_tls = _mock_connect(monkeypatch, "freefall.live.openai.connect", ws_tls)
    remote = OpenAIRealtimeBackend("m", api_key="k-" + "1" * 16, base_url="https://api.openai.com/v1")
    asyncio.run(remote.connect("sys", []))
    assert cap_tls["url"] == "wss://api.openai.com/v1/realtime?model=m"
    assert cap_tls["kw"]["ssl"] is not None

    # Compatible delta aliases and secret redaction
    secret = "xai-" + "s" * 20
    pcm = b"\x01\x02\x03\x04"
    msgs = [
        json.dumps({"type": "response.text.delta", "delta": "hi "}),
        json.dumps({"type": "response.audio_transcript.delta", "delta": "there"}),
        json.dumps({"type": "response.audio.delta", "delta": base64.b64encode(pcm).decode()}),
        json.dumps({"type": "error", "error": {"message": f"bad key {secret}"}}),
    ]
    b._ws = _dummy_ws(msgs)

    async def collect():
        return [ev async for ev in b.events() if ev]

    async def collect_four():
        it = b.events()
        return [await anext(it) for _ in range(4)]

    evs = asyncio.run(collect_four())
    assert evs[0] == LiveEvent("transcript_out", text="hi ")
    assert evs[1] == LiveEvent("transcript_out", text="there")
    assert evs[2] == LiveEvent("audio_out", audio=pcm)
    assert evs[3].kind == "error" and secret not in evs[3].text and MARK in evs[3].text

    # Clean close() suppresses closed error
    b._ws = Mock(recv=AsyncMock(side_effect=ConnectionClosed(Close(1000, "bye"), None)))
    b._closed = True
    closed_evs = asyncio.run(collect())
    assert closed_evs == [LiveEvent("closed")]

    # Unexpected close yields error + closed
    b2 = OpenAIRealtimeBackend("gpt-realtime-2.1", api_key="k-" + "1" * 16)
    b2._ws = Mock(recv=AsyncMock(side_effect=ConnectionClosed(Close(1011, "boom"), None)))
    unclean = asyncio.run(_drain(b2.events()))
    assert [e.kind for e in unclean] == ["error", "closed"]

    assert fallbacks("openai-realtime:gpt-realtime-2.1") == ("openai-realtime:gpt-realtime-2.1-mini",)


async def _drain(ait):
    return [ev async for ev in ait]


def test_xai_backend_protocol_transcripts_audio_frames_and_pricing(monkeypatch):
    key = "xai-" + "a" * 20
    assert key not in redact(f"rejected {key}")
    assert MARK in redact(f"rejected {key}")
    assert PER_MINUTE["grok-voice-latest"] == 0.08
    assert PER_MINUTE["grok-voice-3.0"] == 0.08
    assert Usage(in_text=1_000_000).cost("grok-voice-latest") == 4.0
    assert fallbacks("xai:grok-voice-3.0") == ("xai:grok-voice-latest",)

    ws = _dummy_ws([])
    cap = _mock_connect(monkeypatch, "freefall.live.openai.connect", ws)
    b = XAIRealtimeBackend("grok-voice-3.0", api_key=key, silence_ms=250, speak=True, voice="ara")
    assert b.name == "xai:grok-voice-3.0"
    assert b.accepts_frames is False
    assert b.max_fps == 0.0

    asyncio.run(b.connect("sys prompt", TOOLS))
    assert cap["url"] == "wss://api.x.ai/v1/realtime?model=grok-voice-3.0"
    assert cap["kw"]["additional_headers"] == {"Authorization": f"Bearer {key}"}
    assert cap["kw"]["ssl"] is not None
    sent_update = json.loads(ws.send.await_args.args[0])
    assert sent_update["type"] == "session.update"
    sess = sent_update["session"]
    assert sess["instructions"] == "sys prompt"
    assert sess["voice"] == "ara"
    assert sess["turn_detection"] == {"type": "server_vad", "silence_duration_ms": 250}
    assert sess["audio"]["input"] == {"format": {"type": "audio/pcm", "rate": 24000}}
    assert sess["audio"]["output"] == {"format": {"type": "audio/pcm", "rate": 24000}}
    assert {t["name"] for t in sess["tools"]} == {"act", "find", "check", "say", "task", "draw"}

    # Audio-only backend refuses frames and LiveAgent._frames exits cleanly
    frame = Frame(b"jpg", 10, 10, 0.0, seq=1)
    assert asyncio.run(b.send_frame(frame)) is False
    session = Mock(ring=Mock(wait_for=AsyncMock(side_effect=AssertionError("should not poll ring"))))
    agent = LiveAgent(session, b, None, None)
    asyncio.run(agent._frames())

    # Cumulative input_audio_transcription.updated replaces user_text instead of appending
    pcm = b"\x05\x00\x06\x00"
    msgs = [
        json.dumps({"type": "conversation.item.input_audio_transcription.updated", "transcript": "Helo?"}),
        json.dumps({"type": "conversation.item.input_audio_transcription.updated", "transcript": "Hello, world"}),
        json.dumps({"type": "conversation.item.input_audio_transcription.completed", "transcript": "Hello, world."}),
        json.dumps({"type": "response.output_audio.delta", "delta": base64.b64encode(pcm).decode()}),
        json.dumps({"type": "response.output_audio_transcript.delta", "delta": "Opening"}),
        json.dumps(
            {
                "type": "response.function_call_arguments.done",
                "call_id": "call_1",
                "name": "say",
                "arguments": '{"text":"hi"}',
            }
        ),
    ]
    b._ws = _dummy_ws(msgs)

    async def run_events():
        s = Mock(clock=Mock(now=lambda: 1.0), emit=AsyncMock(), emit_media=AsyncMock())
        ag = LiveAgent(s, b, None, None, speak=True)
        it = b.events()
        e1 = await anext(it)
        await ag._on_event(e1)
        assert ag.user_text == "Helo?"
        e2 = await anext(it)
        await ag._on_event(e2)
        assert ag.user_text == "Hello, world"
        e3 = await anext(it)
        await ag._on_event(e3)
        assert ag.user_text == "Hello, world."
        e4 = await anext(it)
        assert e4 == LiveEvent("audio_out", audio=pcm)
        e5 = await anext(it)
        assert e5 == LiveEvent("transcript_out", text="Opening")
        e6 = await anext(it)
        assert e6 == LiveEvent("tool_call", call_id="call_1", name="say", args={"text": "hi"})

    asyncio.run(run_events())


def test_openai_compatible_optional_key_dedup_and_egress(monkeypatch):
    ws = _dummy_ws([])
    cap = _mock_connect(monkeypatch, "freefall.live.openai.connect", ws)
    b = OpenAICompatibleRealtimeBackend("local-voice", base_url="http://localhost:8000/v1")
    assert b.name == "openai-compatible:local-voice"
    asyncio.run(b.connect("sys", []))
    assert cap["url"] == "ws://localhost:8000/v1/realtime?model=local-voice"
    assert "ssl" not in cap["kw"]
    assert "additional_headers" not in cap["kw"]

    # When API key is supplied, Bearer header is sent
    ws2 = _dummy_ws([])
    cap2 = _mock_connect(monkeypatch, "freefall.live.openai.connect", ws2)
    token = "tok-" + "k" * 16
    b2 = OpenAICompatibleRealtimeBackend("proxy-voice", api_key=token, base_url="https://voice.example/v1")
    asyncio.run(b2.connect("sys", []))
    assert cap2["kw"]["additional_headers"] == {"Authorization": f"Bearer {token}"}
    assert cap2["kw"]["ssl"] is not None

    # Deduplicate when proxy emits both arguments.done and output_item.done for same call_id
    msgs = [
        json.dumps(
            {
                "type": "response.function_call_arguments.done",
                "call_id": "dup_1",
                "name": "say",
                "arguments": '{"text":"once"}',
            }
        ),
        json.dumps(
            {
                "type": "response.output_item.done",
                "item": {
                    "type": "function_call",
                    "status": "completed",
                    "call_id": "dup_1",
                    "name": "say",
                    "arguments": '{"text":"once"}',
                },
            }
        ),
        json.dumps(
            {
                "type": "response.output_item.done",
                "item": {
                    "type": "function_call",
                    "status": "completed",
                    "call_id": "unique_2",
                    "name": "say",
                    "arguments": '{"text":"twice"}',
                },
            }
        ),
    ]
    b._ws = _dummy_ws(msgs)

    async def collect_calls():
        it = b.events()
        return [await anext(it), await anext(it)]

    calls = asyncio.run(collect_calls())
    assert calls == [
        LiveEvent("tool_call", call_id="dup_1", name="say", args={"text": "once"}),
        LiveEvent("tool_call", call_id="unique_2", name="say", args={"text": "twice"}),
    ]

    # Egress: loopback allowed, remote blocked unless allowlisted
    lo_cfg = Config(base_urls={**Config().base_urls, "openai-compatible": "http://127.0.0.1:8000/v1"})
    assert egress.check("live provider", "openai-realtime-compatible:m", lo_cfg) == "openai-realtime-compatible:m"
    rem_cfg = Config(base_urls={**Config().base_urls, "openai-compatible": "https://voice.example/v1"})
    with pytest.raises(ValueError, match="not allowed"):
        egress.check("live provider", "openai-realtime-compatible:m", rem_cfg)
    rem_cfg.allowed_providers = ["openai-realtime-compatible"]
    assert egress.check("live provider", "openai-realtime-compatible:m", rem_cfg) == "openai-realtime-compatible:m"


def test_gemini_live_voice_and_create_accepts_speak():
    setup = build_setup_message("gemini-live-1", LiveSessionConfig(voice="Puck"))["setup"]
    assert setup["generationConfig"]["speechConfig"] == {"voiceConfig": {"prebuiltVoiceConfig": {"voiceName": "Puck"}}}
    plain = build_setup_message("gemini-live-1", LiveSessionConfig())["setup"]
    assert "speechConfig" not in plain

    cfg = Config()
    cfg.api_key = lambda vendor: "gem-" + "g" * 16  # type: ignore[method-assign]
    b = make_backend("gemini-live:gemini-live-1", cfg, speak=True, voice="Kore")
    assert isinstance(b, GeminiLiveBackend)
    assert b.config.voice == "Kore"


def test_config_cli_untrusted_and_doctor(tmp_path, monkeypatch, capsys):
    # CLI serve flags parse into config
    args = cli.build_parser().parse_args(["serve", "--live-provider", "xai:grok-voice-3.0", "--live-voice", "ara"])
    cfg = cli._config_from_args(args)
    assert cfg.live_provider == "xai:grok-voice-3.0"
    assert cfg.live_voice == "ara"

    # Environment variables apply
    monkeypatch.setenv("FREEFALL_LIVE_PROVIDER", "openai-realtime:gpt-realtime-2.1-mini")
    monkeypatch.setenv("FREEFALL_LIVE_VOICE", "verse")
    env_cfg = load_config()
    assert env_cfg.live_provider == "openai-realtime:gpt-realtime-2.1-mini"
    assert env_cfg.live_voice == "verse"
    monkeypatch.delenv("FREEFALL_LIVE_PROVIDER")
    monkeypatch.delenv("FREEFALL_LIVE_VOICE")

    # Untrusted ./freefall.toml drops live_provider and live_voice
    monkeypatch.chdir(tmp_path)
    (tmp_path / "freefall.toml").write_text('live_provider = "xai:grok-voice-latest"\nlive_voice = "rex"\n')
    untrusted_cfg = load_config()
    assert untrusted_cfg.live_provider == Config().live_provider
    assert untrusted_cfg.live_voice == ""
    assert "live_provider" in capsys.readouterr().err

    # doctor reports xai key row and Live mode line without adding a blocking fix
    toml = tmp_path / "user.toml"
    toml.write_text(
        'provider = "fake:demo"\ndecider = "local"\nlive_provider = "xai:grok-voice-latest"\nlive_voice = "eve"\n'
    )
    monkeypatch.setattr(cli, "_perm_checks", lambda: [])
    monkeypatch.setattr(cli, "app_selection", lambda: (None, None))
    monkeypatch.setattr(cli, "_port_open", lambda *a: False)
    monkeypatch.setattr(cli, "chatgpt_plan_check", lambda c: ("not used", None))
    monkeypatch.setattr(cli, "agent_accounts_check", lambda: [])
    monkeypatch.delenv("XAI_API_KEY", raising=False)
    assert cli.main(["doctor", "--config", str(toml)]) == 0
    out = capsys.readouterr().out
    assert "xai" in out and "XAI_API_KEY" in out
    assert "live=xai:grok-voice-latest" in out
    assert "Live mode: xai:grok-voice-latest, voice=eve (key missing (XAI_API_KEY))" in out
