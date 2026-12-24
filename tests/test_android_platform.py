"""`platform: "android"`: the planner writes for a touch phone (no desktop
shortcuts, tap-first wording), the safety gate follows the same pc rules as
Windows and Linux without the Windows shell deny list, instant commands resolve
on android, and the Hindi voice guarantee the Android docs promise holds in the
prompt chain (stt_language -> LANGUAGE_PROMPT)."""

import asyncio
import json
from pathlib import Path

import pytest

from brain_host import as_brain_host

from freefall import instant
from freefall.audio.stt import language_name, normalize_language
from freefall.brain.loop import global_shortcut, private_drive_shortcut
from freefall.brain.prompt import system_prompt
from freefall.commands import parse_line
from freefall.config import Config
from freefall.safety.gate import SafetyGate
from freefall.server.dispatch import WireGate
from freefall.server.session import PLATFORMS, Session


def test_android_prompt_is_a_phone_not_a_desktop():
    p = system_prompt(platform="android")
    assert "operates an Android phone" in p
    for mac in ("cmd+l", "cmd+space", "cmd+tab", "Spotlight", "macOS", "Mission Control"):
        assert mac not in p, mac
    for phrase in (
        "press return, press escape, press tab",
        "press escape goes Back",
        "press home returns to the home screen",
        "no cmd or win key",
        "Click a text field first to focus it",
        "drag with your finger",
        "Never send, delete, buy, post or submit",
        "always write the command words above in English",
    ):
        assert phrase in p, phrase
    # Touch wording replaced the desktop mouse line in-app.
    assert "use the mouse: pick the app's pen" not in p
    # Guide says phone, not Mac or computer.
    g = system_prompt(platform="android", guide=True)
    assert "their Android phone" in g
    assert "their Mac" not in g and "their Android computer" not in g


def test_android_session_create_and_gate(monkeypatch):
    as_brain_host(monkeypatch, "android")

    async def create(**extra):
        s = Session(Config(provider="fake", decider="fake"))
        try:
            await s.create(
                {"mode": "dry-run", "modes": ["dry-run", "drive", "guide"], "platform": "android", **extra}
            )
            return s.platform, s.brain().cfg.platform, WireGate(s, None)
        finally:
            s.tasks.close()

    platform, planner, gate = asyncio.run(create())
    assert (platform, planner, gate.platform) == ("android", "android", "android")
    # pc rules (ctrl is the shortcut key), no Windows shell deny list.
    assert not gate.needs_risk_check(parse_line("press ctrl+l"))
    assert gate.rule_check(parse_line("press ctrl+w")).action == "confirm"
    assert gate.rule_check(parse_line("press alt+f4")).action == "confirm"
    assert gate.rule_check(parse_line('type "del /f /s /q *"')) is None, "Windows-only deny"
    # A named platform that is not in PLATFORMS is still refused.
    with pytest.raises(ValueError):
        asyncio.run(create(platform="android2"))


def test_android_has_no_global_shortcuts(monkeypatch):
    as_brain_host(monkeypatch, "android")
    for line in ("press cmd+space", "press alt+tab", "press cmd+tab", "press control+escape"):
        cmd = parse_line(line)
        assert not global_shortcut(cmd, "android"), line
        assert not private_drive_shortcut(cmd, "android"), line
    # Every platform in PLATFORMS resolves without a KeyError.
    for p in PLATFORMS:
        global_shortcut(parse_line("press ctrl+l"), p)


def test_instant_commands_resolve_on_android():
    # Off macOS: browser keys are ctrl/alt chords, which the phone client maps.
    got = instant.match("reload", platform="android", app="Firefox")
    assert got is not None and got.keys == ("control", "r"), got
    back = instant.match("go back", platform="android", app="Firefox")
    assert back is not None and back.keys == ("alt", "left"), back
    # Unknown platform still raises.
    with pytest.raises(ValueError):
        instant.match("reload", platform="beos", app="Firefox")


def test_schema_platform_enum_includes_android():
    path = Path(__file__).resolve().parents[1] / "protocol" / "freefall-protocol.v1.json"
    spec = json.loads(path.read_text(encoding="utf-8"))
    enum = spec["$defs"]["SessionCreate"]["properties"]["platform"]["enum"]
    assert enum == ["macos", "windows", "linux", "android"]


def test_hindi_voice_reaches_the_prompt():
    # The voice-only Hindi guarantee: STT language config names Hindi, the
    # planner is told to read and answer in it (UI stays English).
    assert normalize_language("hi-IN") == "hi" and normalize_language("hi") == "hi"
    assert language_name("hi") == "Hindi"
    p = system_prompt(platform="android", language="hi")
    assert "the user speaks Hindi" in p
    assert "say, done and label text is in Hindi" in p
    assert "Command words stay in English" in p
    # English UI words are untouched when no language is set.
    assert "Language:" not in system_prompt(platform="android")
