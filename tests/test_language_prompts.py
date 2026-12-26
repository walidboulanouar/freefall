"""The prompts name the spoken language; the code sent to speech services stays the ISO one.

Offline: no speech service, no microphone, no key. A code Freefall cannot
name used to reach both prompts bare ("the user speaks my"), which reads as a
word instead of a language (#3313).
"""

from freefall.audio.languages import LANGUAGES, language_name, normalize_language
from freefall.audio.stt import GeminiTranscription, OpenAITranscription
from freefall.brain.prompt import system_prompt

LOOPBACK = "http://127.0.0.1:1"


def stt_prompt(code: str) -> str:
    return GeminiTranscription("gemini-3.5-flash-lite", None, LOOPBACK, language=code).prompt


def planner_language_line(code: str) -> str:
    return next(line for line in system_prompt(language=code).splitlines() if line.startswith("Language:"))


def test_burmese_is_named_in_both_prompts():
    assert normalize_language("my-MM") == "my"
    assert language_name("my-MM") == "Burmese"
    assert stt_prompt("my-MM").startswith("The speaker uses Burmese. ")
    assert "the user speaks Burmese." in planner_language_line("my-MM")
    # The bare code is gone from both: it read as a word, not a language.
    assert "uses my." not in stt_prompt("my-MM")
    assert "speaks my." not in planner_language_line("my-MM")


def test_the_code_sent_to_speech_services_stays_the_iso_one():
    assert OpenAITranscription("whisper-1", "k", LOOPBACK, language="my-MM").form()["language"] == "my"
    assert GeminiTranscription("gemini-3.5-flash-lite", None, LOOPBACK, language="my-MM").language == "my"


def test_a_code_freefall_cannot_name_is_labelled_instead_of_printed_bare():
    assert "sw" not in LANGUAGES
    labelled = 'the language with ISO 639-1 code "sw"'
    assert stt_prompt("sw-KE").startswith(f"The speaker uses {labelled}. ")
    assert f"the user speaks {labelled}." in planner_language_line("sw-KE")
    assert "uses sw." not in stt_prompt("sw-KE")
    assert "speaks sw." not in planner_language_line("sw-KE")
    # A code Freefall cannot name still reaches the speech service as itself.
    assert OpenAITranscription("whisper-1", "k", LOOPBACK, language="sw-KE").form()["language"] == "sw"


def test_the_prompt_phrase_names_a_language_or_labels_the_code():
    from freefall.audio.languages import language_phrase

    assert language_phrase("my-MM") == "Burmese"
    assert language_phrase("sw-KE") == 'the language with ISO 639-1 code "sw"'
    assert language_phrase("") == "" == language_phrase("auto")


def test_a_named_language_reads_as_before():
    for code, name in (("ko", "Korean"), ("pt-BR", "Portuguese"), ("zh-Hans", "Chinese")):
        assert language_name(code) == name
        assert stt_prompt(code).startswith(f"The speaker uses {name}. ")
        assert f"the user speaks {name}." in planner_language_line(code)


def test_no_language_set_names_nothing():
    assert stt_prompt("") == GeminiTranscription._PROMPT
    assert "Language:" not in system_prompt(language="")
