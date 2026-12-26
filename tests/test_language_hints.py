"""Offline regression coverage for language names in voice and planner prompts."""

import asyncio

import httpx
import pytest

from freefall.audio.languages import language_name, normalize_language
from freefall.audio.stt import GeminiTranscription, OpenAITranscription
from freefall.brain.prompt import system_prompt


@pytest.mark.parametrize(
    ("locale", "expected"),
    [
        ("my", "Burmese"),
        ("my-MM", "Burmese"),
        ("MY_MM", "Burmese"),
        ("id-ID", "the language with ISO 639 code 'id'"),
        ("fil-PH", "the language with ISO 639 code 'fil'"),
        ("ko-KR", "Korean"),
    ],
)
def test_language_name(locale, expected):
    assert language_name(locale) == expected


@pytest.mark.parametrize(
    ("locale", "expected"),
    [
        ("my-MM", "Burmese"),
        ("id-ID", "the language with ISO 639 code 'id'"),
        ("ko-KR", "Korean"),
    ],
)
def test_voice_language_hint(locale, expected):
    stt = GeminiTranscription("gemini-3.5-flash-lite", None, "http://127.0.0.1:1", language=locale)
    assert stt.prompt.startswith(f"The speaker uses {expected}.")


@pytest.mark.parametrize(
    ("locale", "expected"),
    [
        ("my-MM", "Burmese"),
        ("id-ID", "the language with ISO 639 code 'id'"),
        ("ko-KR", "Korean"),
    ],
)
def test_planner_language_hint(locale, expected):
    planner = system_prompt(language=locale)
    assert f"the user speaks {expected}." in planner
    assert "Command words stay in English" in planner


@pytest.mark.parametrize(("locale", "expected_code"), [("my-MM", "my"), ("id-ID", "id")])
def test_transcription_wire_language_is_unchanged(monkeypatch, locale, expected_code):
    requests = []

    def handler(request: httpx.Request) -> httpx.Response:
        requests.append(request.read())
        return httpx.Response(200, json={"text": "ok"})

    async def run():
        async with httpx.AsyncClient(transport=httpx.MockTransport(handler)) as fake_client:
            monkeypatch.setattr("freefall.audio.stt.client", lambda *_: fake_client)
            stt = OpenAITranscription("whisper-1", "test-key", "http://127.0.0.1:1", language=locale)
            assert await stt.transcribe(b"\0\0" * 1600, 16000) == "ok"
            assert stt.last_request["language"] == expected_code

    asyncio.run(run())
    assert normalize_language(locale) == expected_code
    assert len(requests) == 1
    assert f'name="language"\r\n\r\n{expected_code}\r\n'.encode() in requests[0]


@pytest.mark.parametrize("locale", [None, "", "auto", "detect"])
def test_auto_detection_has_no_language_hint(locale):
    assert language_name(locale) == ""
    stt = GeminiTranscription("gemini-3.5-flash-lite", None, "http://127.0.0.1:1", language=locale or "")
    assert stt.prompt == GeminiTranscription._PROMPT
    assert "Language: the user speaks" not in system_prompt(language=normalize_language(locale))
