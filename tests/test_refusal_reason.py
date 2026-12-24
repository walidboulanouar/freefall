"""A step the app refused stops the task with the real reason, not a generic one.

23 Dec 2026: a click on a toolbar button was refused and the user saw only
"command failed or denied", so nobody could tell what to fix.
"""

import asyncio

import pytest
from brain_host import as_brain_host
from test_background_recovery import planner, refuse
from test_server import client, send, until

from freefall.server.dispatch import MAYBE_SENT, REFUSAL_REASONS, refusal_reason


@pytest.mark.parametrize("code", sorted(REFUSAL_REASONS))
def test_known_refusals_are_explained_with_their_code(code):
    for verb in ("click", "scroll", "drag", "type", "el_type", "open"):
        why = refusal_reason(f"{code}: detail", verb=verb)
        assert why.startswith(REFUSAL_REASONS[code]) and why.endswith(f" ({code})")
        # The words fit the step, and never claim more than is known.
        assert "clicked" not in why
        assert ("Nothing was typed" in why) == (verb in ("type", "el_type") and code not in MAYBE_SENT)
        assert ("Nothing was sent" in why) == (verb not in ("type", "el_type") and code not in MAYBE_SENT)


def test_client_text_never_reaches_the_reason():
    assert "Secret App" not in refusal_reason("off_target_window: blocked by Secret App")
    assert refusal_reason("something Secret App said") == "command failed or denied"


def test_a_denied_step_says_so():
    assert refusal_reason(None, "deny").startswith("that step was not allowed")
    # A no to typing into a password field, asked after the client refused.
    assert refusal_reason("denied: the user said no to Secret App", "deny") == refusal_reason(None, "deny")
    assert refusal_reason(None) == refusal_reason(5) == "command failed or denied"


@pytest.mark.parametrize("mode", ["drive", "background"])
@pytest.mark.parametrize(
    ("line", "code", "tail"),
    [
        ("scroll 10 10 0 3", "off_target_window", "Nothing was sent"),
        ('type "hello"', "target_not_front", "Nothing was typed"),
        ("click 10 10", "target_changed", None),
        ('open "Missing"', "open_failed", "Nothing was sent"),
    ],
)
def test_the_stopped_task_shows_the_reason(monkeypatch, mode, line, code, tail):
    as_brain_host(monkeypatch, "macos")
    planner(monkeypatch, [[line]], [])

    async def run():
        async with client(mode, platform="macos", drive_consent=True) as (ws, s):
            s.cfg.provider = "openrouter:test/planner"
            await send(ws, "input.text.append", text="do the thing")
            command = (await until(ws, "computer.commands"))["cmds"][0]
            assert command["line"] == line
            await refuse(ws, command, f"{code}: Secret App")
            message = (await until(ws, "error"))["message"]
            notes = s.tasks.notes(s.tasks.list()[-1].id)
            assert notes and notes[-1] == message
            assert REFUSAL_REASONS[code] in message and f"({code})" in message
            assert "Secret App" not in message and "command failed or denied" not in message
            assert tail is None or tail in message

    asyncio.run(run())


@pytest.mark.parametrize(
    ("scope", "reason"),
    [
        ("escape", "User stopped the task"),
        ("user-input", "User input interrupted the task"),
        ("permission", "The app stopped the task"),
        ("mcp", "A connected agent stopped the task"),
    ],
)
def test_a_stop_names_who_stopped_it(scope, reason):
    async def run():
        async with client() as (ws, s):
            await send(ws, "input.text.append", text="test")
            await until(ws, "computer.commands")
            key = s.current
            if scope == "mcp":
                await s.call("stop")
            else:
                await send(ws, "computer.input.nack", scope=scope, cmd_ids=[], released=[])
                await until(ws, "task.updated", state="stopped")
            assert s.tasks.notes(key)[-1] == reason

    asyncio.run(run())
