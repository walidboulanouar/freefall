"""Claude's thinking comes out of max_tokens, so a turn needs room for both.

Claude 5 models think unless told not to. With only the planner's own 600
tokens, a turn that thinks for longer ends with no command at all ("the
planner returned no text"), or with its last line cut. Offline: a mock
transport that spends max_tokens the way the API does.
"""

import asyncio
import json

import httpx
import pytest

from freefall.cli import _ping, main
from freefall.config import Config
from freefall.providers import _http, get_provider
from freefall.providers.anthropic import THINKING_HEADROOM, output_budget
from test_brain import make

REPLY = ["click ", "640 ", "300\n", 'done "', 'clicked"\n']  # one token each


def claude(thinking, sent):
    """Thinks for `thinking` tokens, then writes REPLY until max_tokens is used up."""

    def handle(request):
        body = json.loads(request.content)
        sent.append(body)
        room = max(0, body["max_tokens"] - thinking)
        text = REPLY[:room]
        spent = min(thinking, body["max_tokens"])
        events = [
            {"type": "message_start", "message": {"usage": {"input_tokens": 1800}}},
            {"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}},
            {"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "x"}},
            *({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": t}} for t in text),
            {
                "type": "message_delta",
                "delta": {"stop_reason": "end_turn" if room >= len(REPLY) else "max_tokens"},
                "usage": {
                    "output_tokens": spent + len(text),
                    "output_tokens_details": {"thinking_tokens": spent},
                },
            },
            {"type": "message_stop"},
        ]
        return httpx.Response(200, text="".join(f"data: {json.dumps(e)}\n\n" for e in events))

    return handle


@pytest.fixture(autouse=True)
def _key(monkeypatch):
    monkeypatch.setenv("ANTHROPIC_API_KEY", "test")


def with_claude(monkeypatch, thinking, work):
    sent = []

    async def go():
        async with httpx.AsyncClient(transport=httpx.MockTransport(claude(thinking, sent))) as client:
            monkeypatch.setattr(_http, "client", lambda base_url="": client)
            return await work()

    return asyncio.run(go()), sent


# 598: the thinking fits in 600 but the reply does not. 700: nothing is left.
@pytest.mark.parametrize("thinking", [0, 598, 700, 2000])
def test_a_turn_that_thinks_still_gets_its_commands(monkeypatch, thinking):
    brain, *_ = make("", verify_done=False)
    brain.provider = get_provider("anthropic:claude-haiku-5-5", Config())
    logged = []
    log = brain._log
    brain._log = lambda kind, **kw: (logged.append((kind, kw)), log(kind, **kw))
    result, sent = with_claude(monkeypatch, thinking, lambda: brain.run("click the button"))
    assert (result.status, result.error, result.commands) == ("done", None, 2)
    assert len(sent) == 1
    (turn,) = [kw for kind, kw in logged if kind == "turn_done"]
    assert turn["thinking_tokens"] == thinking


def test_a_short_check_gets_room_too(monkeypatch):
    """The doctor's ping asks for 20 tokens."""
    (ok, message), _ = with_claude(monkeypatch, 300, lambda: _ping("anthropic:claude-haiku-5-5", Config()))
    assert ok, message


@pytest.mark.parametrize(
    "model, thinks",
    [
        ("claude-haiku-5-5", True),
        ("claude-haiku-5-5-20261001", True),
        ("claude-sonnet-5", True),
        ("claude-opus-5-6", True),
        ("claude-fable-5-2", True),
        ("claude-next", True),  # a name we cannot read: room it does not use costs nothing
        ("claude-haiku-4-5-20251001", False),  # thinks only when asked
        ("claude-sonnet-4-20250514", False),
        ("claude-opus-4-8", False),
        ("claude-3-5-haiku-20241022", False),
        ("other-model", False),  # behind a compatible server: its output cap is unknown
    ],
)
def test_only_models_that_think_unasked_get_headroom(model, thinks):
    assert output_budget(model, 600) == 600 + (THINKING_HEADROOM if thinks else 0)


@pytest.mark.parametrize(
    "fields, shown",
    [
        (dict(input_tokens=1800, output_tokens=705, thinking_tokens=700), "tokens: 1800 in, 705 out (700 thinking)"),
        (dict(input_tokens=1800, output_tokens=5, thinking_tokens=0), "tokens: 1800 in, 5 out\n"),
        (dict(input_tokens=1800, output_tokens=5), "tokens: 1800 in, 5 out\n"),  # a log from before
        (dict(input_tokens=None, output_tokens=5), None),
    ],
)
def test_replay_shows_what_a_turn_spent_on_thinking(tmp_path, capsys, fields, shown):
    path = tmp_path / "run.jsonl"
    path.write_text(json.dumps({"t": 1.0, "type": "turn_done", "text": "wait 5\n", **fields}) + "\n", encoding="utf-8")
    assert main(["replay", str(path)]) == 0
    out = capsys.readouterr().out
    assert (shown in out) if shown else ("tokens:" not in out)


@pytest.mark.parametrize("details, expected", [({"reasoning_tokens": 40}, 40), (None, None), ({}, None), ([1], None)])
def test_openrouter_reports_reasoning_tokens(monkeypatch, details, expected):
    monkeypatch.setenv("OPENROUTER_API_KEY", "test")
    usage = {"prompt_tokens": 7, "completion_tokens": 50, "completion_tokens_details": details}
    body = f"data: {json.dumps({'choices': [{'delta': {'content': 'wait 5'}}], 'usage': usage})}\n\ndata: [DONE]\n\n"

    async def go():
        async with httpx.AsyncClient(transport=httpx.MockTransport(lambda _: httpx.Response(200, text=body))) as client:
            monkeypatch.setattr(_http, "client", lambda base_url="": client)
            p = get_provider("openrouter:any/model", Config())
            assert [c async for c in p.stream([])] == ["wait 5"]
            return p.timing.thinking_tokens

    assert asyncio.run(go()) == expected
