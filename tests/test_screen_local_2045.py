"""public #2045: the brain says when only the voice leaves this computer.

A planner on this Mac with cloud speech-to-text and a cloud planner gave the
app the same company name, so both read "Screen → OpenAI". session.created now
carries screen_local. It is true only when no frame or app text can leave
outside Live; anything unclear is false. No model, network or screen here."""

import asyncio
import json
from pathlib import Path

import pytest

from freefall.config import Config
from freefall.safety.egress import screen_stays_local
from freefall.server.session import Session

STT = "openai:gpt-4o-mini-transcribe"


@pytest.fixture(autouse=True)
def no_server_addresses(monkeypatch):
    for vendor in ("OLLAMA", "LMSTUDIO", "VLLM", "NEMOTRON", "OPENAI_COMPATIBLE", "DEXTER"):
        for name in (f"FREEFALL_{vendor}_BASE_URL", f"FREEFALL_{vendor}_URL"):
            monkeypatch.delenv(name, raising=False)


def cfg(**kw) -> Config:
    return Config(**{"provider": "ollama:qwen2.5vl:7b", "decider": "local", "stt": STT, **kw})


@pytest.mark.parametrize(
    "changes, want",
    [
        ({}, True),  # cloud speech-to-text is the voice, not the screen
        ({"stt": "whisper-local"}, True),
        ({"decider": "structured:ollama:qwen2.5vl:7b"}, True),
        ({"allowed_providers": ["lmstudio"], "allowed_deciders": ["heuristic"]}, True),
        ({"pointer": "off"}, True),
        ({"pointer": "dexter:ws://127.0.0.1:8770/ws"}, True),
        ({"provider": "openai:gpt-6-luna"}, False),
        ({"provider": "chatgpt:default"}, False),
        ({"decider": "openai:gpt-6-luna"}, False),  # the safety check gets the newest frame
        ({"decider": "structured:openai:gpt-6-luna"}, False),
        ({"allowed_providers": ["openrouter"]}, False),  # an MCP caller may pick it
        ({"allowed_deciders": ["*"]}, False),
        ({"base_urls": {"ollama": "http://gpu-box.lan:11434/v1"}}, False),
        # Ollama's cloud models: the server here sends the frames on.
        ({"provider": "ollama:gemma4:cloud"}, False),
        ({"provider": "ollama:qwen3-vl:235b-cloud"}, False),
        ({"provider": "ollama:Qwen3-VL:235B-Cloud"}, False),
        ({"decider": "structured:ollama:gemma4:cloud"}, False),
        ({"allowed_providers": ["ollama:gemma4:cloud"]}, False),
        (
            {
                "provider": "openai-compatible:gemma4:cloud",
                "base_urls": {"openai-compatible": "http://127.0.0.1:11434/v1"},
            },
            False,
        ),
        ({"provider": "ollama:cloud-vl:7b"}, True),  # only the tag's end says so
        ({"pointer": "dexter:wss://pointer.example.com/ws"}, False),
        ({"pointer": "dexter"}, False),  # no address set: unclear
        ({"pointer": "someone-new"}, False),
    ],
)
def test_screen_stays_local(changes, want):
    assert screen_stays_local(cfg(**changes)) is want


def test_a_server_address_from_the_shell_counts(monkeypatch):
    """The app cannot see this variable of a brain started by hand; the brain can."""
    monkeypatch.setenv("FREEFALL_OLLAMA_BASE_URL", "http://gpu-box.lan:11434/v1")
    assert screen_stays_local(cfg()) is False


@pytest.mark.parametrize("decider, want", [("local", True), ("openai:gpt-6-luna", False)])
def test_session_created_reports_it_and_fits_the_protocol(decider, want):
    from jsonschema import Draft202012Validator

    spec = Path(__file__).resolve().parents[1] / "protocol" / "freefall-protocol.v1.json"
    validator = Draft202012Validator(json.loads(spec.read_text(encoding="utf-8")))
    sent = []

    class WS:
        async def send(self, msg):
            sent.append(json.loads(msg))

    async def create():
        await Session(cfg(provider="fake:demo", decider=decider), ws=WS()).create(
            {"mode": "dry-run", "modes": ["dry-run"]}
        )

    asyncio.run(create())
    event = next(e for e in sent if e["type"] == "session.created")
    assert event["data"]["screen_local"] is want
    assert event["data"]["voice_local"] is False
    assert not list(validator.iter_errors(event))
