"""Offline tests for the turn-based Groq Live bridge."""

from __future__ import annotations

import asyncio
import json

import httpx

from freefall.config import Config
from freefall.live import LIVE_VENDORS, make_backend
from freefall.live import groq as groq_live
from freefall.live.base import Usage
from freefall.providers import _http
from freefall.providers.base import ProviderError
from freefall.types import Frame


def _sse(events: list[dict]) -> httpx.Response:
    body = "".join(f"data: {json.dumps(e)}\n\n" for e in events) + "data: [DONE]\n\n"
    return httpx.Response(200, content=body.encode(), headers={"content-type": "text/event-stream"})


def test_parse_actions_and_sanitize_act_lines():
    raw = """```
- **SAY:** "Opening it now"
ACT: open "Google Chrome" | press KEY[ENTER]
ACT: click @"Search button"
ACT: scroll down
DRAW: step 1 @"Save" "Here"
TASK_ADD: Check logs
```"""
    parsed = groq_live.parse_actions(raw)
    assert ("say", "Opening it now") in parsed
    assert ("task_add", "Check logs") in parsed

    acts = [v for k, v in parsed if k == "act"]
    valid, draws, delegates = groq_live.sanitize_act_lines(acts)
    assert 'open "Google Chrome"' in valid
    assert "press enter" in valid
    assert 'click @"Search button"' in valid
    assert "scroll down" in delegates
    assert draws == []

    # Plain prose falls back to SAY
    assert groq_live.parse_actions("All done here.") == [("say", "All done here.")]


def test_sanitize_routes_draw_and_non_pointer_refs():
    valid, draws, delegates = groq_live.sanitize_act_lines(
        ['circle @"Logo" 20', 'type @"Search" "hello"', "press cmd+t"]
    )
    assert valid == ["press cmd+t"]
    assert draws == ['circle @"Logo" 20']
    assert delegates == ['type @"Search" "hello"']


def test_needs_vision_heuristic():
    assert groq_live.needs_vision("what is on my screen?", has_frame=True) is True
    assert groq_live.needs_vision("what is on my screen?", has_frame=False) is False
    assert groq_live.needs_vision("what is two plus two?", has_frame=True) is False


def test_make_backend_registers_groq_live(monkeypatch):
    assert LIVE_VENDORS["groq-live"] == "groq"
    monkeypatch.setenv("GROQ_API_KEY", "test-key")
    cfg = Config()
    cfg.set_key_env("groq", "GROQ_API_KEY")
    backend = make_backend("groq-live:qwen/qwen3.8-27b", cfg)
    assert isinstance(backend, groq_live.GroqLiveBackend)
    assert backend.fast_model == "openai/gpt-oss-20b"
    assert backend.base_url == groq_live.GROQ_LIVE_DEFAULT_BASE_URL
    assert backend._key == "test-key"


def test_create_does_not_reuse_non_groq_openai_compatible_credentials(monkeypatch):
    monkeypatch.setenv("GROQ_API_KEY", "groq-only-key")
    monkeypatch.setenv("OPENAI_COMPATIBLE_API_KEY", "other-vendor-key")
    cfg = Config()
    cfg.set_key_env("groq", "GROQ_API_KEY")
    cfg.base_urls["openai-compatible"] = "https://private-vllm.example.com/v1"
    backend = make_backend("groq-live:qwen/qwen3.8-27b", cfg)
    assert backend.base_url == groq_live.GROQ_LIVE_DEFAULT_BASE_URL
    assert backend._key == "groq-only-key"

    # Without a groq key, a non-Groq openai-compatible key must not be sent to Groq.
    monkeypatch.delenv("GROQ_API_KEY", raising=False)
    cfg_no_groq = Config()
    cfg_no_groq.base_urls["openai-compatible"] = "https://private-vllm.example.com/v1"
    try:
        make_backend("groq-live:qwen/qwen3.8-27b", cfg_no_groq)
        raise AssertionError("expected ProviderError when no Groq key is configured")
    except ProviderError:
        pass

    # When openai-compatible explicitly targets Groq, reusing its URL/key is allowed.
    cfg_compat_groq = Config()
    cfg_compat_groq.base_urls["openai-compatible"] = "https://api.groq.com/openai/v1"
    backend2 = make_backend("groq-live:qwen/qwen3.8-27b", cfg_compat_groq)
    assert backend2.base_url == "https://api.groq.com/openai/v1"
    assert backend2._key == "other-vendor-key"


def test_gpt_oss_routing_sets_max_tokens_600_and_text_only(monkeypatch):
    seen: list[dict] = []

    def handler(req: httpx.Request) -> httpx.Response:
        seen.append(json.loads(req.content))
        return _sse(
            [
                {"choices": [{"delta": {"content": "SAY: Four.\n"}}]},
                {"choices": [], "usage": {"prompt_tokens": 50, "completion_tokens": 8}},
            ]
        )

    c = httpx.AsyncClient(transport=httpx.MockTransport(handler))
    monkeypatch.setattr(_http, "client", lambda base_url="": c)

    async def go():
        b = groq_live.GroqLiveBackend(api_key="test-key", speak=False)
        await b.send_frame(Frame(b"jpg", 640, 360, 0.0))
        await b.send_text("what is two plus two?")
        events = []
        while True:
            ev = await asyncio.wait_for(b._q.get(), timeout=2.0)
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await b.close()
        return events

    events = asyncio.run(go())
    assert len(seen) == 1
    assert seen[0]["model"] == "openai/gpt-oss-20b"
    assert seen[0]["max_tokens"] == 600
    assert seen[0]["reasoning_effort"] == "low"
    assert isinstance(seen[0]["messages"][-1]["content"], str)  # no image attached
    assert any(ev.kind == "transcript_out" and "Four." in ev.text for ev in events)


def test_vision_429_falls_back_to_fast_text_model(monkeypatch):
    calls: list[str] = []
    seen_system: list[str] = []

    async def fake_call_groq(self, model, messages, images):
        calls.append(model)
        seen_system.append(messages[0].content)
        if model == self.model:
            raise ProviderError("rate limited", status=429)
        return "SAY: Fallback worked.\n", Usage(in_text=20, out_text=5)

    monkeypatch.setattr(groq_live.GroqLiveBackend, "_call_groq", fake_call_groq)

    async def go():
        b = groq_live.GroqLiveBackend(api_key="test-key", speak=False)
        await b.send_frame(Frame(b"jpg", 640, 360, 0.0))
        await b.send_text("what is on my screen?")
        events = []
        while True:
            ev = await asyncio.wait_for(b._q.get(), timeout=2.0)
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await b.close()
        return events

    events = asyncio.run(go())
    assert calls == ["qwen/qwen3.8-27b", "openai/gpt-oss-20b"]
    assert "rate-limited" in seen_system[1]
    assert any(ev.kind == "transcript_out" and "Fallback worked." in ev.text for ev in events)


def test_delegate_never_emits_concurrent_act_or_draw(monkeypatch):
    async def fake_call_groq(self, model, messages, images):
        return 'ACT: press cmd+t\nDRAW: circle @"Box" 10\nDELEGATE: scroll down and click next\n', Usage()

    monkeypatch.setattr(groq_live.GroqLiveBackend, "_call_groq", fake_call_groq)

    async def go():
        b = groq_live.GroqLiveBackend(api_key="test-key", speak=False)
        await b.send_text("open a tab and scroll down")
        events = []
        while True:
            ev = await asyncio.wait_for(b._q.get(), timeout=2.0)
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await b.close()
        return events

    events = asyncio.run(go())
    tools = [ev for ev in events if ev.kind == "tool_call"]
    assert len(tools) == 1
    assert tools[0].name == "task" and tools[0].args["op"] == "delegate"


def test_instant_fast_path_skips_llm(monkeypatch):
    def boom(*args, **kwargs):
        raise AssertionError("LLM must not be called on instant commands")

    monkeypatch.setattr(groq_live.GroqLiveBackend, "_call_groq", boom)

    async def go():
        b = groq_live.GroqLiveBackend(api_key="test-key", speak=False, context_fn=lambda: ("macos", None))
        await b.send_text("open Safari")
        events = []
        while True:
            ev = await asyncio.wait_for(b._q.get(), timeout=2.0)
            events.append(ev)
            if ev.kind == "turn_complete":
                break
        await b.close()
        return events

    events = asyncio.run(go())
    tools = [ev for ev in events if ev.kind == "tool_call"]
    assert len(tools) == 1
    assert tools[0].name == "act" and tools[0].args["lines"] == ['open "Safari"']


def test_spawn_turn_cancels_previous_active_turn():
    cancelled: list[str] = []

    async def go():
        b = groq_live.GroqLiveBackend(api_key="test-key", speak=False)
        started = asyncio.Event()

        async def slow():
            started.set()
            try:
                await asyncio.sleep(10)
            except asyncio.CancelledError:
                cancelled.append("first")
                raise

        b._spawn_turn(slow())
        await started.wait()

        async def second():
            return None

        b._spawn_turn(second())
        await b._turn_task
        await asyncio.sleep(0)
        await b.close()

    asyncio.run(go())
    assert cancelled == ["first"]
