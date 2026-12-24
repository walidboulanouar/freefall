"""The fast pointer: known controls by picture, models behind it, never a guess."""

import asyncio
import base64
import io
import json

import pytest
from PIL import Image, ImageDraw

pytest.importorskip("numpy")  # in the app's brain; the default install has none

from freefall.act.executor import Executor
from freefall.act.quartz import DryRunBackend
from freefall.brain.loop import Brain, BrainConfig
from freefall.capture.gate import encode_jpeg
from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.config import Config
from freefall.decide.fake import FakeDecider
from freefall.fastpath.book import FORMAT, Book, BookError, instruction, key
from freefall.fastpath.match import Scene, pixels
from freefall.fastpath.pointer import CHANGE_TIMEOUT_S, FastPointer, ModelGrounder
from freefall.point import PointerError, get_pointer
from freefall.providers.fake import FakeProvider
from freefall.safety.gate import SafetyGate
from freefall.safety.killswitch import KillSwitch
from freefall.types import DisplayGeometry, Frame

SIZE = (640, 400)


def button(d, x, y, word, ink="black", fill="#dde6f0"):
    d.rectangle((x, y, x + 69, y + 23), fill=fill, outline="#667788")
    d.text((x + 14, y + 6), word, fill=ink)


def screen(*buttons, title="Harbor Ledger"):
    im = Image.new("RGB", SIZE, "white")
    d = ImageDraw.Draw(im)
    d.rectangle((0, 0, 640, 24), fill="#eef1f5")
    d.text((280, 6), title, fill="black")
    for b in buttons:
        button(d, *b)
    return im


def png(im):
    buf = io.BytesIO()
    im.save(buf, "PNG")
    return base64.b64encode(buf.getvalue()).decode()


BASE = screen((40, 60, "Save"), (140, 60, "Post"))


def book_data(**source):
    return dict(
        format=FORMAT,
        source=dict(synthetic=True, patient_free=True, **source) if not source else source,
        screens=[
            dict(
                app="ledger",
                size=list(SIZE),
                landmark=png(BASE.crop((270, 2, 370, 22))),
                controls=[
                    dict(name="Save", patch=png(BASE.crop((36, 56, 114, 88))), at=[39, 16]),
                    dict(name="Post", patch=png(BASE.crop((136, 56, 214, 88))), at=[39, 16]),
                ],
            )
        ],
    )


def frame(im, t=0.0, **kw):
    return Frame(encode_jpeg(im, 85), *SIZE, t, display=DisplayGeometry(1, 0, 0, *SIZE, 2.0), **kw)


def find(im, target="the Save button"):
    hit = Book.read(book_data()).find(Scene(im), target)
    return hit and (hit.x, hit.y)


# ---------------------------------------------------------------- the matcher
def test_a_known_control_is_found_where_it_was_and_where_it_moved():
    assert find(BASE) == (75, 72)
    x, y = find(screen((203, 151, "Save"), (40, 60, "Post")))
    assert abs(x - 238) <= 1 and abs(y - 163) <= 1


@pytest.mark.parametrize(
    "im",
    [
        screen((140, 60, "Post")),  # not on this screen
        screen((40, 60, "Save", "#b0b6bd", "#eef1f4"), (140, 60, "Post")),  # greyed out
        screen((40, 60, "Save"), (40, 160, "Save")),  # two of them
        screen((40, 60, "Safe"), (140, 60, "Post")),  # one letter off
        screen((40, 60, "Save"), title="Another App"),  # another screen
        BASE.resize((320, 200)),  # another scale
    ],
    ids=["missing", "greyed", "twice", "lookalike", "other-screen", "other-size"],
)
def test_anything_unsure_is_no_answer(im):
    assert find(im) is None


def test_a_flat_picture_matches_nothing():
    assert Scene(BASE).find(pixels(Image.new("RGB", (40, 20), "white"))) == []


# -------------------------------------------------------------------- the book
def test_a_book_must_say_it_is_synthetic_and_patient_free():
    for source in (
        dict(synthetic=True),
        dict(synthetic=True, patient_free="yes"),
        dict(synthetic=False, patient_free=True),
    ):
        with pytest.raises(BookError, match="patient-free"):
            Book.read(book_data(**source))


def test_a_book_never_holds_a_whole_screen():
    data = book_data()
    data["screens"][0]["controls"][0]["patch"] = png(BASE)
    with pytest.raises(BookError, match="at most 320"):
        Book.read(data)


@pytest.mark.parametrize(
    "bad", [{}, [], {"format": "x"}, {**book_data(), "screens": []}, {**book_data(), "screens": [{}]}]
)
def test_a_malformed_book_is_refused(bad):
    with pytest.raises(BookError):
        Book.read(bad)


def test_an_unreadable_book_is_refused_without_its_path(tmp_path):
    with pytest.raises(BookError) as e:
        Book.load(tmp_path / "none.json")
    assert str(tmp_path) not in str(e.value)


def test_names_match_exactly_but_for_case_and_the_kind_word():
    assert key('the "Save" button') == key("Save") == key("SAVE icon")
    assert key("Save all") != key("Save")
    assert instruction("Click the Save button.") == ("click", "the Save button")
    assert instruction("double-click the row") == ("double", "the row")
    assert instruction("Drag the slider to 40") is None


# ----------------------------------------------------------------- the pointer
class Ring(FrameRing):
    pass


def run(pointer, ring, text="Click the Save button", on_send=None, ok=True, **kw):
    sent = []

    async def dispatch(line):
        sent.append(line)
        if on_send:
            on_send()
        return ok

    return asyncio.run(pointer.point(text, frames=ring, dispatch=dispatch, **kw)), sent


def ringed(im=BASE):
    ring = FrameRing()
    ring.push(frame(im))
    return ring


def grounder(*replies):
    p = FakeProvider(script=list(replies))
    p.coordinate_space = "norm1000"
    return ModelGrounder(p), p


AFTER = screen((40, 60, "Save", "white", "#1f6fc4"), (140, 60, "Post"))


def test_a_known_control_needs_no_model():
    model, provider = grounder()
    ring = ringed()
    res, sent = run(
        FastPointer(Book.read(book_data()), model, None), ring, on_send=lambda: ring.push(frame(AFTER, 1.0))
    )
    assert (res.status, sent) == ("done", ["click 75 72"])
    assert provider.calls == []


def test_a_click_that_changes_nothing_is_said_and_never_sent_again(monkeypatch):
    monkeypatch.setattr("freefall.fastpath.pointer.CHANGE_TIMEOUT_S", 0.05)
    assert CHANGE_TIMEOUT_S == 2.5
    res, sent = run(FastPointer(Book.read(book_data()), None, None), ringed())
    assert res.status == "timeout" and "did not change" in res.detail and len(sent) == 1


def test_a_small_change_the_capture_gate_misses_still_counts():
    ring = ringed()
    ticked = BASE.copy()
    ImageDraw.Draw(ticked).rectangle((500, 300, 514, 314), fill="#1f6fc4")
    after = frame(ticked, 1.0, changed=False)
    res, _ = run(FastPointer(Book.read(book_data()), None, None), ring, on_send=lambda: ring.push(after))
    assert res.status == "done"


def test_an_unknown_control_goes_to_the_small_model_and_is_checked():
    # 117,180 is 75,72. The second look is on the crop at 0,0 of 213x133: 75,72 is 352,541 there.
    small, p = grounder('{"x": 117, "y": 180}', '{"x": 352, "y": 541}')
    large, q = grounder()
    ring = ringed()
    res, sent = run(FastPointer(None, small, large), ring, on_send=lambda: ring.push(frame(AFTER, 1.0)))
    assert res.status == "done" and len(p.calls) == 2 and q.calls == []
    assert len(sent) == 1 and abs(int(sent[0].split()[1]) - 75) <= 1


def test_two_looks_that_disagree_go_to_the_large_model_then_to_nothing():
    small, _ = grounder('{"x": 117, "y": 180}', '{"x": 900, "y": 900}')
    large, q = grounder("NOT_VISIBLE")
    res, sent = run(FastPointer(None, small, large), ringed())
    assert (res.status, sent) == ("impossible", []) and len(q.calls) == 1


@pytest.mark.parametrize("reply", ["", "over there", '{"x": 1200, "y": 5}', '{"x": -1, "y": 5}', "NOT_VISIBLE"])
def test_a_bad_answer_is_never_a_click(reply):
    small, _ = grounder(reply)
    res, sent = run(FastPointer(None, small, None), ringed())
    assert (res.status, sent) == ("impossible", [])


def test_a_stop_during_the_look_sends_nothing():
    small, p = grounder('{"x": 117, "y": 180}', '{"x": 352, "y": 541}')
    res, sent = run(FastPointer(None, small, None), ringed(), should_stop=lambda: len(p.calls) > 0)
    assert (res.status, sent, len(p.calls)) == ("stopped", [], 1)


def test_a_screen_that_moved_under_the_look_is_looked_at_again():
    ring = ringed()
    moved = screen((300, 200, "Save"), (140, 60, "Post"))

    class Slow(FastPointer):
        async def ground(self, *a, **k):
            g = await super().ground(*a, **k)
            if ring.newest().t == 0:
                ring.push(frame(moved, 0.5))
            return g

    res, sent = run(Slow(Book.read(book_data()), None, None), ring, on_send=lambda: ring.push(frame(AFTER, 1.0)))
    assert res.status == "done" and sent == ["click 335 212"]


def test_a_blank_frame_and_a_tripped_guard_click_nothing():
    ring = FrameRing()
    ring.push(frame(BASE, meta={"blank": True}))
    pointer = FastPointer(Book.read(book_data()), None, None)
    assert run(pointer, ring)[1] == []

    def guard(_):
        raise ValueError("lit outside the box")

    res, sent = run(FastPointer(Book.read(book_data()), None, None, guard), ringed())
    assert res.status == "error" and "guard" in res.detail and sent == []


# -------------------------------------------------------- inside the real brain
def brain(pointer, decider, confirm=None):
    clock, ks = SessionClock(), KillSwitch()
    ring = ringed()
    backend = DryRunBackend()
    b = Brain(
        provider=FakeProvider(script=['point "Click the Save button"\n', 'done "ok"\n']),
        decider=decider,
        ring=ring,
        executor=Executor(backend, clock, ks),
        gate=SafetyGate(decider, confirm=confirm, live=True),
        clock=clock,
        killswitch=ks,
        config=BrainConfig(max_turns=2),
        printer=lambda msg: None,
        pointer=pointer,
    )
    return b, backend


def test_the_gate_still_stands_in_front_of_a_fast_click():
    async def no(*_):
        return False

    for risk, clicks in ((0, 1), (4, 0)):
        b, backend = brain(
            FastPointer(Book.read(book_data()), None, None), FakeDecider({"risk": risk, "step_done": 0.9}), no
        )
        b.cfg.dry_run = False
        asyncio.run(b.run("save it"))
        assert [e.kind for e in backend.posted].count("mouse_down") == clicks


# --------------------------------------------------------------------- config
def test_the_fast_pointer_never_uses_a_model_off_this_computer(tmp_path):
    path = tmp_path / "book.json"
    path.write_text(json.dumps(book_data()))
    cfg = Config(pointer="fast", fast_book=str(path))
    assert get_pointer("fast", cfg).name == "fast"
    for spec in ("openrouter:x/y", "openai:gpt-x", "gemini:g"):
        with pytest.raises(PointerError, match="only uses models on this computer"):
            get_pointer("fast", Config(pointer="fast", fast_small=spec))
    away = Config(pointer="fast", fast_small="ollama:qwen3-vl:4b-instruct")
    away.base_urls["ollama"] = "http://203.0.113.9:11434/v1"
    with pytest.raises(PointerError, match="only uses models on this computer"):
        get_pointer("fast", away)
    with pytest.raises(PointerError, match="needs a control book or a local model"):
        get_pointer("fast", Config(pointer="fast"))


def test_a_working_directory_config_cannot_choose_the_book_or_models():
    from freefall.config import CWD_CONFIG_UNTRUSTED

    assert {"pointer", "fast_book", "fast_small", "fast_large"} <= CWD_CONFIG_UNTRUSTED
