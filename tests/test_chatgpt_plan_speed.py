"""ChatGPT plan: a step ends when its command lines are in, and `codex_speed`.

Codex answers the model's tool call and then asks the model once more, only for
a closing message Freefall never reads. The step used to wait for it.

In-memory transport only: no Codex, no model, no account.
"""

import asyncio

import pytest

import freefall.config as config
from freefall.providers import chatgpt
from freefall.providers.base import Message
from freefall.types import Frame

MSGS = [Message("system", "SYSTEM PROMPT"), Message("user", "Task: open a new tab")]
FRAME = Frame(b"\xff\xd8jpeg", 64, 40, 0.0)
CLOSING_MESSAGE_S = 30  # far past WAIT_S: a step that waits for it fails the test
WAIT_S = 3


def note(method, **params):
    return {"method": method, "params": {"threadId": "T", "turnId": "U", **params}}


def call(rid, *lines):
    args = {"callId": f"c{rid}", "tool": chatgpt.TOOL_NAME, "arguments": {"lines": list(lines)}}
    return {"id": rid, **note("item/tool/call", **args)}


def usage(tokens_in, tokens_out):
    """Codex sends this when one model reply is complete."""
    return note(
        "thread/tokenUsage/updated", tokenUsage={"last": {"inputTokens": tokens_in, "outputTokens": tokens_out}}
    )


COMPLETED = note("turn/completed", turn={"id": "U", "status": "completed"})


class Codex(chatgpt.Transport):
    """Plays `script` after turn/start; a number in it is a wait in seconds."""

    def __init__(self, script):
        self.script = script
        self.out: asyncio.Queue = asyncio.Queue()
        self.sent: list[dict] = []
        self.player: asyncio.Task | None = None

    async def recv(self):
        return await self.out.get()

    async def close(self):
        if self.player:
            self.player.cancel()
        await self.out.put(None)

    async def send(self, msg):
        self.sent.append(msg)
        results = {
            "account/read": {"account": {"type": "chatgpt", "planType": "plus"}},
            "mcpServerStatus/list": {"data": [], "nextCursor": None},
            "thread/start": {"thread": {"id": "T"}},
            "turn/start": {"turn": {"id": "U", "status": "inProgress", "items": []}},
        }
        method = msg.get("method")
        if method and "id" in msg:
            await self.out.put({"id": msg["id"], "result": results.get(method, {})})
        if method == "turn/start":
            self.player = asyncio.create_task(self.play())

    async def play(self):
        for step in self.script:
            if isinstance(step, (int, float)):
                await asyncio.sleep(step)
            else:
                await self.out.put(step)

    def params(self, method):
        return [m["params"] for m in self.sent if m.get("method") == method]


def step(script, **options):
    """One planner step against `script`: (its lines, its timing, the Codex side)."""

    async def go():
        codex = Codex(script)
        p = chatgpt.ChatGPTProvider(
            "", argv=["codex", "app-server"], transport_factory=lambda argv, cwd: codex, **options
        )
        try:
            async with asyncio.timeout(WAIT_S):
                lines = [str(c) async for c in p.stream(MSGS, images=[FRAME])]
            await asyncio.sleep(0.05)  # let the fire-and-forget interrupt go out
            return lines, p.timing, codex
        finally:
            await chatgpt.close_all()

    return asyncio.run(go())


def test_a_step_does_not_wait_for_the_closing_message():
    lines, timing, codex = step(
        [call(7, "press ctrl+t", 'done "ok"'), usage(8250, 37), CLOSING_MESSAGE_S, usage(8340, 4), COMPLETED]
    )
    assert lines == ["press ctrl+t\n", 'done "ok"\n']
    assert (timing.input_tokens, timing.output_tokens) == (8250, 37)  # the reply that planned the step
    assert codex.params("turn/interrupt") == [{"threadId": "T", "turnId": "U"}]  # the second request stops
    assert next(m for m in codex.sent if m.get("id") == 7 and "result" in m)["result"]["success"] is True


def test_every_tool_call_of_the_reply_runs():
    lines, _, _ = step([call(7, "press tab"), 0.1, call(8, "press tab"), usage(8250, 60), CLOSING_MESSAGE_S, COMPLETED])
    assert lines == ["press tab\n", "press tab\n"]


def test_a_reply_without_lines_does_not_end_the_step():
    lines, _, _ = step([usage(8000, 12), 0.1, call(7, "press ctrl+t"), usage(8250, 37), CLOSING_MESSAGE_S, COMPLETED])
    assert lines == ["press ctrl+t\n"]


def test_lines_written_as_chat_text_still_arrive():
    text = note("item/agentMessage/delta", itemId="a", delta="press ctrl+t")
    lines, _, codex = step([text, usage(8250, 9), 0.1, COMPLETED])
    assert lines == ["press ctrl+t\n"]
    assert codex.params("turn/interrupt") == []  # this turn completed by itself


def test_a_codex_that_reports_no_tokens_ends_as_before():
    lines, _, codex = step([call(7, "press ctrl+t"), 0.1, COMPLETED])
    assert lines == ["press ctrl+t\n"]
    assert codex.params("turn/interrupt") == []


@pytest.mark.parametrize("speed, tier", [("fast", "priority"), ("standard", "default")])
def test_codex_speed_asks_for_the_tier(speed, tier):
    _, _, codex = step([call(7, "press ctrl+t"), COMPLETED], speed=speed)
    assert codex.params("thread/start")[0]["serviceTier"] == tier


def test_without_codex_speed_the_users_codex_config_decides():
    _, _, codex = step([call(7, "press ctrl+t"), COMPLETED])
    assert "serviceTier" not in codex.params("thread/start")[0]


def load(monkeypatch, tmp_path, text="", env=None):
    monkeypatch.setattr(config, "CONFIG_PATHS", [tmp_path / "none.toml", config.CWD_CONFIG])
    monkeypatch.chdir(tmp_path)
    if env is not None:
        monkeypatch.setenv("FREEFALL_CODEX_SPEED", env)
    path = tmp_path / "user.toml"
    path.write_text(text, encoding="utf-8")
    return config.load_config(path)


def test_codex_speed_reaches_the_provider(monkeypatch, tmp_path):
    cfg = load(monkeypatch, tmp_path, 'codex_speed = "Fast"\n')
    assert cfg.codex_speed == "fast"
    monkeypatch.setattr(chatgpt, "find_codex", lambda cfg: None)
    assert chatgpt.create("", cfg).speed == "fast"
    assert load(monkeypatch, tmp_path, env="standard").codex_speed == "standard"


def test_a_wrong_codex_speed_says_what_to_write(monkeypatch, tmp_path):
    with pytest.raises(config.ConfigError, match="codex_speed must be fast, standard or empty"):
        load(monkeypatch, tmp_path, 'codex_speed = "turbo"\n')


def test_a_cloned_repo_cannot_turn_on_the_fast_tier(monkeypatch, tmp_path, capsys):
    monkeypatch.setattr(config, "CONFIG_PATHS", [tmp_path / "none.toml", config.CWD_CONFIG])
    monkeypatch.chdir(tmp_path)
    (tmp_path / "freefall.toml").write_text('codex_speed = "fast"\n', encoding="utf-8")
    assert config.load_config().codex_speed == ""
    assert "codex_speed" in capsys.readouterr().err
