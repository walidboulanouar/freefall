"""The user's own instant commands (src/freefall/phrases.py): stored on this
computer, matched before any model, run through the usual gate. No TCP, model
or real input."""

import asyncio
import json
import stat
import sys
from concurrent.futures import ThreadPoolExecutor

import pytest

from brain_host import as_brain_host
from test_instant import NoNetwork, ack, client, send, until

from freefall import datadir
from freefall.app_notes import AppNotesError
from freefall.cli import main
from freefall.phrases import MAX_PHRASES, MAX_SAY, PhraseError, Phrases


@pytest.fixture
def store(tmp_path):
    return Phrases.in_data_dir(tmp_path / "data")


@pytest.mark.parametrize(
    "heard",
    [
        "neue notiz",
        "Neue Notiz.",
        "  neue   notiz! ",
        "please neue notiz",
        "Freefall, neue Notiz",
        "neue notiz, please",
    ],
)
def test_dictation_noise_does_not_matter(store, heard):
    store.add("Neue Notiz", "press cmd+n")
    assert store.command_for(heard, None) == "press cmd+n"


@pytest.mark.parametrize("heard", ["neue notizen", "neue notiz für Anna", "notiz", "", "...", "neue notiz " * 40])
def test_only_the_whole_phrase_matches(store, heard):
    store.add("neue notiz", "press cmd+n")
    assert store.command_for(heard, None) is None


@pytest.mark.parametrize(
    "say, other",
    [
        ("nächster tab", "nachster tab"),
        ("नया टैब", "नय टब"),  # vowel signs carry meaning
        ("新しいタブ", "新しいタ"),
        ("می\u200cخواهم", "می خواهم"),  # a zero-width non-joiner is not a space
    ],
)
def test_phrases_in_any_language(store, say, other):
    store.add(say, "press cmd+t")
    assert store.command_for(say, None) == "press cmd+t"
    assert store.command_for(other, None) is None


def test_decomposed_accents_match(store):
    store.add("n\u00e4chster tab", "next tab")
    assert store.command_for("na\u0308chster tab", None) == "next tab"


def test_a_phrase_for_one_app_wins_there_and_never_matches_elsewhere(store):
    store.add("new one", "press cmd+n", "Notes")
    assert store.command_for("new one", "Mail") is None
    assert store.command_for("new one", None) is None
    store.add("new one", "press cmd+t")
    assert store.command_for("new one", "notes.app") == "press cmd+n"
    assert store.command_for("new one", "Mail") == "press cmd+t"


@pytest.mark.parametrize("do", ["", "book a flight", "open Mail and reply to Anna", "again", "neue notiz"])
def test_only_instant_commands_can_be_named(store, do):
    with pytest.raises(PhraseError, match="not an instant command"):
        store.add("go", do)
    assert not store.path.exists()


@pytest.mark.parametrize("say", ["", " ", "?!", "x" * (MAX_SAY + 1), "a\x07b", "stop", "Stop!", "arrête"])
def test_unusable_phrases_are_refused(store, say):
    with pytest.raises(PhraseError):
        store.add(say, "press cmd+n")


def test_keys_and_card_numbers_are_not_stored(store):
    for secret in ("sk-proj-" + "a1B2c3D4" * 5, "4111 1111 1111 1111"):
        with pytest.raises(PhraseError, match="plain text") as err:
            store.add("my secret", f'type "{secret}"')
        assert secret not in str(err.value)
    assert not store.path.exists()


def test_adding_again_changes_it_and_remove_forgets_it(store):
    assert store.add("new one", "press cmd+n")[1] is False
    assert store.add("New one!", "press cmd+t")[1] is True
    assert [p.do for p in store.all()] == ["press cmd+t"]
    assert not store.remove("new one", "Notes")
    assert store.remove("new one")
    assert not store.path.exists()


def test_the_cap_still_lets_a_phrase_change(store):
    entries = [{"say": f"phrase {i}", "do": "undo", "app": ""} for i in range(MAX_PHRASES + 5)]
    store.path.parent.mkdir()
    store.path.write_text(json.dumps({"version": 1, "phrases": entries}), encoding="utf-8")
    assert len(store.all()) == MAX_PHRASES
    with pytest.raises(PhraseError, match="at most"):
        store.add("one more", "undo")
    assert store.add("phrase 3", "press cmd+n")[1] is True


@pytest.mark.parametrize("text", ["{", "[]", '{"version": 1}', '{"version": 2, "phrases": []}'])
def test_a_broken_file_means_no_phrases_and_is_never_overwritten(store, text):
    store.path.parent.mkdir()
    store.path.write_text(text, encoding="utf-8")
    assert store.command_for("go", None) is None
    with pytest.raises(PhraseError):
        store.add("go", "undo")
    assert store.path.read_text(encoding="utf-8") == text
    assert "freefall phrases clear" in "\n".join(datadir.report(store.path.parent))


def test_a_hand_edited_file_keeps_only_what_add_accepts(store):
    good = {"say": "go", "do": "undo"}
    bad = [7, {}, {"say": "x", "do": "delete everything"}, {"say": 3, "do": "undo"}, {"say": "stop", "do": "undo"}]
    store.path.parent.mkdir()
    store.path.write_text(json.dumps({"version": 1, "phrases": [*bad, good]}), encoding="utf-8")
    assert [(p.say, p.do, p.app) for p in store.all()] == [("go", "undo", "")]


@pytest.mark.skipif(sys.platform == "win32", reason="POSIX file modes")
def test_the_file_is_owner_only(store):
    store.add("go", "undo")
    assert stat.S_IMODE(store.path.stat().st_mode) == 0o600


def test_parallel_writers_lose_nothing(store):
    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(lambda i: store.add(f"phrase {i}", "undo"), range(24)))
    assert len(store.all()) == 24


# ---------------------------------------------------------------- session wire
def test_a_phrase_runs_without_a_model_and_only_in_its_app(monkeypatch, tmp_path):
    as_brain_host(monkeypatch, "macos")
    net = NoNetwork(monkeypatch)
    monkeypatch.setenv("OPENAI_API_KEY", "test-key")
    Phrases.in_data_dir(tmp_path).add("neue notiz", "press control+tab", "Notes")

    async def run():
        async with client("background", data_dir=str(tmp_path)) as (ws, s):
            s.state["frontmost_app"] = "Notes"
            await send(ws, "input.text.append", text="Neue Notiz.")
            c = (await until(ws, "computer.commands"))["cmds"][0]
            assert c["line"] == "press control+tab" and c["mode"] == "background"
            await ack(ws, c)
            assert (await until(ws, "task.updated", state="done"))["title"] == "Neue Notiz."
            await asyncio.wait_for(s.job, 1)
            assert net.calls == []

            # In another app, and from anyone but the user, it is an ordinary request.
            s.state["frontmost_app"] = "Mail"
            with pytest.raises(AssertionError, match="a model was built"):
                await s.start("neue notiz", user=True)
            s.state["frontmost_app"] = "Notes"
            with pytest.raises(AssertionError, match="a model was built"):
                await s.start("neue notiz", user=False)

    asyncio.run(run())


def test_the_gate_judges_the_command_not_the_phrase(monkeypatch, tmp_path):
    NoNetwork(monkeypatch)
    Phrases.in_data_dir(tmp_path).add("be nice", 'type "sudo rm -rf ~"')

    async def run():
        async with client("background", data_dir=str(tmp_path)) as (ws, s):
            await send(ws, "input.text.append", text="be nice")
            assert (await until(ws, "computer.safety.finished"))["outcome"] == "block"
            assert "did not run" in (await until(ws, "error", code="instant"))["message"]
            await asyncio.wait_for(s.job, 1)
            assert not s.acted

    asyncio.run(run())


def test_a_browser_command_outside_a_browser_leaves_the_words_as_said(monkeypatch, tmp_path):
    as_brain_host(monkeypatch, "macos")
    NoNetwork(monkeypatch)
    Phrases.in_data_dir(tmp_path).add("scroll down", "new tab")

    async def run():
        async with client(data_dir=str(tmp_path)) as (ws, s):
            for app, line in (("Safari", "press cmd+t"), ("Mail", "scroll 64 48 0 360")):
                s.state["frontmost_app"] = app
                await send(ws, "input.text.append", text="scroll down")
                c = (await until(ws, "computer.commands"))["cmds"][0]
                assert c["line"] == line
                await ack(ws, c)
                await asyncio.wait_for(s.job, 3)

    asyncio.run(run())


# ------------------------------------------------------------------------ CLI
def test_cli(tmp_path, capsys, monkeypatch):
    monkeypatch.setattr("freefall.cli._running_apps", lambda: [("Mail.app", "Courrier")])
    cfg = tmp_path / "config.toml"
    cfg.write_text(f"data_dir = '{tmp_path / 'data'}'\n", encoding="utf-8")

    def cli(*argv):
        code = main(["phrases", "--config", str(cfg), *argv])
        out = capsys.readouterr()
        return code, out.out, out.err

    assert "no phrases yet" in cli()[1]
    assert cli("add", "neue notiz", "press cmd+n", "--app", "Notes") == (
        0,
        'added: "neue notiz" runs press cmd+n (in Notes)\n',
        "",
    )
    assert cli("add", "neue notiz", "press cmd+t", "--app", "Notes")[1].startswith("changed:")
    assert cli("list")[1] == '"neue notiz" runs press cmd+t (in Notes)\n'
    assert "your own phrases" in "\n".join(datadir.report(tmp_path / "data"))
    code, _, err = cli("add", "x", "book a flight")
    assert code == 2 and "not an instant command" in err
    assert '--app "Courrier"' in cli("add", "antworten", "press cmd+r", "--app", "Mail")[2]
    assert cli("remove", "neue notiz")[0] == 1  # it was added for Notes
    assert cli("remove", "neue notiz", "--app", "Notes")[0] == 0
    assert cli("clear")[0] == 0 and "no phrases yet" in cli()[1]


def test_a_held_lock_names_the_phrases(store, monkeypatch):
    import freefall.app_notes as module

    class Busy:
        LK_NBLCK = 1

        def locking(self, *a):
            raise OSError

    monkeypatch.setattr(module, "fcntl", None)
    monkeypatch.setattr(module, "msvcrt", Busy())
    monkeypatch.setattr(module, "LOCK_WAIT_S", 0.01)
    with pytest.raises(AppNotesError, match="kept the phrases locked"):
        store.add("go", "undo")
