"""A stream can have valid events and still give the planner no text (#832)."""

import asyncio

import httpx
import pytest

from freefall.providers import _http
from freefall.providers.openai_compatible import OpenAICompatibleProvider
from test_brain import make

ROLE = 'data: {"choices":[{"delta":{"role":"assistant"}}]}\n\n'
BLANK = 'data: {"choices":[{"delta":{"content":" \\t\\n"}}]}\n\n'
COMMAND = 'data: {"choices":[{"delta":{"content":"done \\"ready\\""}}]}\n\n'
USAGE = 'data: {"choices":[],"usage":{"prompt_tokens":7}}\n\n'
EMPTY_AT_LIMIT = 'data: {"choices":[{"delta":{},"finish_reason":"length"}]}\n\n'
THINKING = 'data: {"choices":[{"delta":{"reasoning_content":"Let me look at the screen"}}]}\n\n'
END = "data: [DONE]\n\n"


# The plain compatible provider, and Ollama's default (thinking off).
PROVIDERS = {
    "openai-compatible": lambda: OpenAICompatibleProvider("test", None, "https://example.invalid"),
    "ollama": lambda: OpenAICompatibleProvider(
        "test", None, "https://example.invalid", vendor="ollama", think_off=True
    ),
}


def plan(monkeypatch, body, *, stop=False, provider="openai-compatible", printed=None):
    brain, _, backend, _ = make("", verify_done=False)
    brain.provider = PROVIDERS[provider]()
    if printed is not None:
        brain.print = printed.append
    requests = []

    def reply(request):
        requests.append(request)
        if stop:
            brain.killswitch.trigger("user stop")
        return httpx.Response(200, text=body, headers={"content-type": "text/event-stream"})

    async def run():
        async with httpx.AsyncClient(transport=httpx.MockTransport(reply)) as client:
            monkeypatch.setattr(_http, "client", lambda base_url: client)
            return await brain.run("read the label")

    result = asyncio.run(run())
    assert len(requests) == 1
    assert not backend.posted
    return result


@pytest.mark.parametrize("provider", PROVIDERS)
@pytest.mark.parametrize("body", [END, USAGE, ROLE + END, BLANK + BLANK + END, EMPTY_AT_LIMIT])
def test_empty_plan_stops_without_sending_the_screen_again(monkeypatch, body, provider):
    result = plan(monkeypatch, body, provider=provider)
    assert result.status == "error" and result.failed_model == f"{provider}:test"
    # A reply cut at the token limit also says so.
    assert result.error.startswith("the planner returned no text")
    assert result.commands == 0


@pytest.mark.parametrize(
    "body, says",
    [
        (EMPTY_AT_LIMIT, "hit its token limit before any text"),
        (THINKING + EMPTY_AT_LIMIT, "spent its whole reply thinking (25 characters) and hit its token limit"),
        (THINKING + END, "only thought (25 characters)"),
    ],
)
def test_an_empty_plan_says_why(monkeypatch, body, says):
    result = plan(monkeypatch, body)  # no effort set: Thinking Off was not asked for
    assert result.status == "error" and result.commands == 0
    assert result.error.startswith("the planner returned no text: ") and says in result.error


def test_thinking_off_also_sends_the_chat_template_switches():
    # synthetic.new ignores reasoning_effort "none"; these turn thinking off there.
    off = {"thinking": False, "enable_thinking": False}
    p = OpenAICompatibleProvider("m", None, "https://example.invalid", reasoning_effort="none")
    assert p.payload([], [], 600)["chat_template_kwargs"] == off
    for effort in ("low", ""):
        p = OpenAICompatibleProvider("m", None, "https://example.invalid", reasoning_effort=effort)
        assert "chat_template_kwargs" not in p.payload([], [], 600)


def test_the_default_ollama_payload_turns_thinking_off_for_llama_cpp_too():
    # llama.cpp behind `ollama:` (base_urls.ollama = ".../8080/v1") ignores
    # reasoning_effort and think; only the template switches stop thinking.
    from freefall.config import Config
    from freefall.providers.openai_compatible import create

    cfg = Config()
    cfg.base_urls = {"ollama": "http://127.0.0.1:8080/v1"}
    p = create("qwen3:8b", cfg, vendor="ollama")
    body = p.payload([], [], 600)
    assert body["chat_template_kwargs"] == {"thinking": False, "enable_thinking": False}
    assert body["reasoning_effort"] == "none" and body["think"] is False


@pytest.mark.parametrize("effort", ["low", "high", "none", ""])
def test_the_reply_budget_stays_the_configured_max_tokens(effort):
    p = OpenAICompatibleProvider("m", None, "https://example.invalid", reasoning_effort=effort)
    assert p.payload([], [], 600)["max_tokens"] == 600


@pytest.mark.parametrize("provider", PROVIDERS)
def test_a_server_that_ignores_thinking_off_is_named(monkeypatch, provider):
    printed = []
    if provider == "openai-compatible":
        monkeypatch.setitem(
            PROVIDERS,
            provider,
            lambda: OpenAICompatibleProvider("test", None, "https://example.invalid", reasoning_effort="none"),
        )
    result = plan(monkeypatch, THINKING + EMPTY_AT_LIMIT, provider=provider, printed=printed)
    assert result.error.startswith("the planner returned no text: the server ignored Thinking Off")
    assert any("the server ignored Thinking Off" in line for line in printed)


def test_a_server_that_thinks_with_thinking_off_is_named_even_when_it_answers(monkeypatch):
    printed = []
    monkeypatch.setitem(
        PROVIDERS,
        "openai-compatible",
        lambda: OpenAICompatibleProvider("test", None, "https://example.invalid", reasoning_effort="none"),
    )
    result = plan(monkeypatch, THINKING + COMMAND + END, printed=printed)
    assert result.status == "done"
    assert sum("ignored Thinking Off" in line for line in printed) == 1


def test_text_can_follow_a_role_and_whitespace_and_end_with_usage(monkeypatch):
    result = plan(monkeypatch, ROLE + BLANK + COMMAND + USAGE + END)
    assert result.status == "done" and result.commands == 1 and result.summary == "ready"


def test_stopping_before_the_first_token_is_not_a_model_failure(monkeypatch):
    result = plan(monkeypatch, END, stop=True)
    assert result.status == "stopped" and result.summary == "user stop"
    assert not result.failed_model


def test_only_a_refusal_of_the_effort_drops_it():
    from freefall.providers.base import ProviderError

    def drops(text, status):
        p = OpenAICompatibleProvider("m", None, "https://example.invalid", reasoning_effort="none")
        return p._drop_rejected_effort(ProviderError(text, status=status)), p.reasoning_effort

    assert drops("HTTP 422 from box.lan: chat_template_kwargs is not allowed", 422) == (True, "")
    p = OpenAICompatibleProvider("m", None, "https://example.invalid", reasoning_effort="none")
    p._drop_rejected_effort(ProviderError("HTTP 400 from box.lan: unknown field reasoning_effort", status=400))
    assert p.thinking_note == "the server refused Thinking Off, so the model may think"
    assert drops("HTTP 400 from box.lan: reasoning_effort must be low, medium or high", 400) == (True, "")
    # The host is not the reason: only the body counts.
    assert drops("HTTP 400 from thinking.example.com: image too large", 400) == (False, "none")
    assert drops("HTTP 500 from box.lan: thinking failed", 500) == (False, "none")
