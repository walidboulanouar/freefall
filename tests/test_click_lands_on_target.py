"""A click lands on the control the model means, whatever numbers it writes.

The replies below were recorded on 23 Dec 2026 from Ollama 0.40.22 on drawn
(not captured) screens. Holo and Qwen3-VL answer on a 0-1000 grid.
Qwen2.5-VL answers in the pixels its server resized the picture to: it saw an
872x576 window as 1120x756, so a click meant for Cancel at (714, 115) was
sent to (917, 147), outside the button.
"""

import asyncio
import json
from io import BytesIO

import pytest
from PIL import Image, ImageDraw

from freefall.act.executor import Executor
from freefall.act.quartz import DryRunBackend
from freefall.brain import Brain, BrainConfig
from freefall.capture.capturer import Capturer
from freefall.capture.model_view import model_view
from freefall.capture.real import NO_CAPTURE, capture_refusal, is_blank
from freefall.capture.ring import FrameRing
from freefall.clock import SessionClock
from freefall.commands import (
    MAX_TILES,
    MIN_TILES,
    NORM1000,
    PIXELS,
    RESIZED,
    TILE,
    Command,
    LineParser,
    Rejected,
    coordinate_space,
    model_space,
    parse_all,
    parse_line,
    px_to_space,
    reply_point,
    resized_size,
)
from freefall.config import Config
from freefall.decide.fake import FakeDecider
from freefall.elements import parse_table
from freefall.live.resolve import ProviderGrounder
from freefall.providers import get_provider
from freefall.safety.gate import SafetyGate
from freefall.safety.killswitch import KillSwitch
from freefall.types import DisplayGeometry, Frame

HOLO4 = "hf.co/Hcompany/Holo4-35B-A3B-GGUF:Q4_K_M"
HOLO31 = "hf.co/Hcompany/Holo-3.1-35B-A3B-GGUF:Q4_K_M"
W, H = 872, 576
CANCEL = (675, 99, 754, 131)  # the Cancel button in that window, x0 y0 x1 y1
DISPLAY = DisplayGeometry(1, 0.0, 0.0, 1744.0, 1152.0, 2.0)  # two points per screenshot pixel


def picture(w=W, h=H, box=CANCEL) -> bytes:
    im = Image.new("RGB", (w, h), "white")
    ImageDraw.Draw(im).rectangle(box, fill="red")
    buf = BytesIO()
    im.save(buf, "JPEG")
    return buf.getvalue()


def inside(x, y, box=CANCEL):
    return box[0] <= x < box[2] and box[1] <= y < box[3]


def fence(text):
    return f"```json\n{text}\n```"


class Model:
    """Replies with `reply` and keeps what it was sent. A callable reply gets
    the size of the picture the model was shown."""

    supports_images, supports_audio_in, name = True, False, "test:model"

    def __init__(self, space, *replies, chunk=7):
        self.coordinate_space, self.replies, self.chunk = space, list(replies), chunk
        self.images, self.prompts = [], []

    async def stream(self, messages, *, images=(), tools=(), max_tokens=0):
        self.images.append(list(images))
        self.prompts.append("\n".join(m.content for m in messages))
        reply = self.replies.pop(0) if self.replies else 'done "ok"\n'
        if callable(reply):
            with Image.open(BytesIO(images[-1].jpeg)) as im:
                reply = reply(*im.size)
        for i in range(0, len(reply), self.chunk):
            yield reply[i : i + self.chunk]


def run(model, *, jpeg=None, live=False, display=DISPLAY, meta=None, **cfg):
    clock, ring, stop = SessionClock(), FrameRing(), KillSwitch()
    ring.push(Frame(jpeg or picture(), W, H, clock.now(), display=display, meta=meta or {}))
    backend = DryRunBackend()
    decider = FakeDecider({"risk": 0, "step_done": 0.9})
    brain = Brain(
        provider=model,
        decider=decider,
        ring=ring,
        executor=Executor(backend, clock, stop, live=live),
        gate=SafetyGate(decider),
        clock=clock,
        killswitch=stop,
        config=BrainConfig(max_turns=2, dry_run=not live, app_response_timeout_s=0.01, **cfg),
        printer=lambda _: None,
    )
    result = asyncio.run(brain.run("press Cancel"))
    downs = [(e.x / 2, e.y / 2) for e in backend.posted if e.kind == "mouse_down"]  # in screenshot pixels
    return result, downs, brain


# ------------------------------------------------------------ model -> space
@pytest.mark.parametrize(
    ("model", "space"),
    [
        (HOLO4, NORM1000),
        (HOLO31, NORM1000),
        ("qwen3-vl:4b-instruct", NORM1000),
        ("qwen2.5vl:7b", RESIZED),
        ("qwen2.5vl:32b", RESIZED),
        ("qwen2.5vl", RESIZED),
        ("qwen/qwen2.5-vl-72b-instruct", RESIZED),
        ("Qwen/Qwen2.5-VL-7B-Instruct", RESIZED),
        ("qwen2.5:32b", PIXELS),  # text only
        ("qwen2.5vlx", PIXELS),
    ],
)
def test_each_local_model_gets_the_space_it_answers_in(model, space):
    assert model_space(model) == space
    assert coordinate_space(get_provider(f"ollama:{model}", Config())) == space


def test_config_can_name_the_resized_space_for_an_alias():
    alias = get_provider("ollama:vision:latest", Config())  # a local copy of qwen2.5vl
    assert coordinate_space(alias) == PIXELS and coordinate_space(alias, "resized") == RESIZED


# -------------------------------------------------------------- resized size
@pytest.mark.parametrize(
    "size", [(872, 576), (1280, 831), (1280, 720), (600, 1000), (1920, 1080), (128, 96), (1280, 60), (60, 1280)]
)
def test_resized_size_is_one_no_server_changes_again(size):
    w, h = resized_size(*size)
    assert w % TILE == 0 and h % TILE == 0
    assert MIN_TILES <= (w // TILE) * (h // TILE) <= MAX_TILES
    assert abs((w / h) / (size[0] / size[1]) - 1) < 0.12  # the shape is kept (tiles are coarse on a thin strip)


@pytest.mark.parametrize("bad", [(0, 5), (5, -1), (None, 5), (5.0, 5)])
def test_resized_size_needs_a_real_size(bad):
    with pytest.raises(ValueError):
        resized_size(*bad)
    with pytest.raises(ValueError):
        LineParser(width=bad[0], height=bad[1], space=RESIZED)


def test_model_view_is_the_size_the_reply_is_read_in():
    frame = Frame(picture(), W, H, 1.0, seq=4, display=DISPLAY)
    shown = model_view(frame, RESIZED)
    with Image.open(BytesIO(shown.jpeg)) as im:
        assert im.size == (shown.width, shown.height) == resized_size(W, H)
    assert (shown.seq, shown.t, shown.display) == (4, 1.0, DISPLAY) and frame.width == W
    assert model_view(frame, NORM1000) is frame and model_view(frame, PIXELS) is frame


@pytest.mark.parametrize("space", [PIXELS, NORM1000, RESIZED])
@pytest.mark.parametrize("size", [(872, 576), (1280, 831), (600, 1000)])
def test_every_place_survives_the_trip_to_the_model_and_back(space, size):
    w, h = size
    for x, y in [(0, 0), (w // 3, h // 7), (w // 2, h // 2), (w - 2, h - 2)]:
        mx, my = px_to_space(x, y, w, h, space)
        (p,) = parse_all(f"click {mx} {my}\n", width=w, height=h, space=space)
        assert abs(p.args["x"] - x) <= 1 + w // 1000 and abs(p.args["y"] - y) <= 1 + h // 1000


def test_resized_edges_and_out_of_picture_points():
    rw, rh = resized_size(W, H)
    (last,) = parse_all(f"click {rw - 1} {rh - 1}", width=W, height=H, space=RESIZED)
    assert last.args["x"] <= W - 1 and last.args["y"] <= H - 1
    for line in (f"click {rw} 5", f"click 5 {rh}", "click -1 5"):
        (bad,) = parse_all(line, width=W, height=H, space=RESIZED)
        assert isinstance(bad, Rejected), line


def test_resized_drag_inspect_and_drawing_are_scaled_too():
    rw, rh = resized_size(W, H)
    half = f"{rw // 2} {rh // 2}"
    d, i, c = parse_all(f"drag 0 0 {half}\ninspect 0 0 {half}\ncircle {half} 100", width=W, height=H, space=RESIZED)
    assert (d.args["x2"], d.args["y2"]) == (W // 2, H // 2)
    assert (i.args["w"], i.args["h"]) == (W // 2, H // 2)
    assert (c.args["x"], c.args["y"]) == (W // 2, H // 2) and 75 <= c.args["r"] <= 81


def test_element_centres_are_listed_in_the_models_numbers():
    el = dict(n=1, role="AXButton", title="Cancel", x=675, y=99, w=79, h=32)
    table = parse_table(dict(table="t", frame_seq=1, frame=[W, H], elements=[el]))
    for space in (PIXELS, NORM1000, RESIZED):
        x, y = map(int, table.lines(space)[0].rsplit("@", 1)[1].split(","))
        (p,) = parse_all(f"click {x} {y}", width=W, height=H, space=space)
        assert inside(p.args["x"], p.args["y"]), space


# --------------------------------------------- recorded replies, end to end
@pytest.mark.parametrize("reply", ["click 819 201", "click 817 197 left", "click 820 197"])
def test_grid_replies_from_holo_and_qwen3_click_the_button(reply):
    _, downs, _ = run(Model(NORM1000, reply + "\n"))
    assert len(downs) == 1 and inside(*downs[0])


def test_qwen25_reply_in_resized_pixels_clicks_the_button():
    cx, cy = (CANCEL[0] + CANCEL[2]) / 2, (CANCEL[1] + CANCEL[3]) / 2
    model = Model(RESIZED, lambda w, h: f"click {round(cx * w / W)} {round(cy * h / H)}\n")
    _, downs, brain = run(model)
    assert len(downs) == 1 and inside(*downs[0])
    rw, rh = resized_size(W, H)
    # The model is shown, and told, one size only: the one it answers in.
    assert (model.images[0][0].width, model.images[0][0].height) == (rw, rh)
    assert f"Screenshot: {rw}x{rh} px" in model.prompts[0] and f"{W}x{H}" not in model.prompts[0]


def test_the_old_reading_of_that_reply_missed_the_button():
    # What was sent before: resized pixels used as frame pixels.
    (p,) = parse_all("click 917 147", width=1280, height=831, space=PIXELS)
    assert not inside(p.args["x"], p.args["y"])


def test_the_cursor_is_told_in_the_models_numbers():
    model = Model(RESIZED, 'done "ok"\n')
    clock, ring, stop = SessionClock(), FrameRing(), KillSwitch()
    ring.push(Frame(picture(), W, H, clock.now(), display=DISPLAY))
    decider = FakeDecider({"risk": 0, "step_done": 0.9})
    brain = Brain(
        provider=model, decider=decider, ring=ring, executor=Executor(DryRunBackend(), clock, stop),
        gate=SafetyGate(decider), clock=clock, killswitch=stop, config=BrainConfig(max_turns=1),
        printer=lambda _: None, cursor=lambda: (872.0, 576.0),
    )  # fmt: skip
    asyncio.run(brain.run("x"))
    rw, rh = resized_size(W, H)
    assert f"Cursor at: {rw // 2} {rh // 2}" in model.prompts[0]


# ---------------------------------------------------------------- JSON
@pytest.mark.parametrize(
    ("reply", "point"),
    [
        ('```json\n[\n\t{"point_2d": [917, 147], "label": "Cancel button"}\n]\n```', (917, 147)),  # qwen2.5vl:7b
        ('```json\n[\n\t{"bbox_2d": [867, 130, 969, 173], "label": "Cancel button"}\n]\n```', (918, 151)),
        ('```json\n{\n  "x": 818,\n  "y": 197\n}\n```', (818, 197)),  # qwen3-vl:4b-instruct
        ('```json\n{\n  "bbox": [773, 170, 866, 228]\n}\n```', (819, 199)),
        ('{"point_2d":[823, 197], "label": "Cancel button"}', (823, 197)),  # Holo 3.1
        ('{"x":818,"y":201}', (818, 201)),
        ("click 819 201", None),
        ("The button is at the top right.", None),
        ('[{"point_2d": [1, 2]}, {"point_2d": [3, 4]}]', None),  # two places: do not guess
        ('{"point_2d": [1, 2], "bbox_2d": [5, 5, 9, 9]}', None),
        ('{"x": 1, "x": 2, "y": 3}', None),
        ('{"x": NaN, "y": 3}', None),
        ('{"x": true, "y": 3}', None),
        ('{"x": "5", "y": 3}', None),
        ('{"x": -5, "y": 3}', None),
        ('{"bbox_2d": [9, 9, 5, 5]}', None),
        ('{"point_2d": [1]}', None),
        ("[]", None),
        ('{"x": 5', None),
        ("[" * 1500, None),
    ],
)
def test_the_one_place_in_a_json_reply(reply, point):
    assert reply_point(reply) == point


def parsed(text, space=NORM1000, chunk=5):
    p = LineParser(width=W, height=H, space=space)
    out = []
    for i in range(0, len(text), chunk):
        out += p.feed(text[i : i + chunk])
    return out + p.flush(), p


@pytest.mark.parametrize("wrap", [str, fence, lambda t: f"```json {t}```", lambda t: f"```json\n[{t}]\n```\n"])
def test_a_json_click_from_the_planner_runs_like_a_line(wrap):
    (cmd,), _ = parsed(wrap('{"action": "click", "point_2d": [819, 201]}'))
    assert isinstance(cmd, Command) and cmd.verb == "click" and inside(cmd.args["x"], cmd.args["y"])
    assert cmd.raw == f"click {cmd.args['x']} {cmd.args['y']} left"


def test_pretty_printed_json_spread_over_lines_and_chunks():
    text = fence(json.dumps({"action": "double_click", "bbox_2d": [773, 170, 866, 228]}, indent=2))
    (cmd,), _ = parsed(text, chunk=3)
    assert cmd.verb == "double" and inside(cmd.args["x"], cmd.args["y"])


@pytest.mark.parametrize(
    "data",
    [
        {"point_2d": [819, 201], "label": "Cancel"},  # where it is, not a request to click it
        {"action": "delete", "point_2d": [819, 201]},
        {"action": "click", "type": "double", "x": 1, "y": 2},
        {"action": "click"},
        {"action": ["click"], "x": 1, "y": 2},
        [{"action": "click", "x": 1, "y": 2}, {"action": "click", "x": 3, "y": 4}],
    ],
)
def test_json_without_one_action_and_one_place_never_clicks(data):
    out, _ = parsed(fence(json.dumps(data)))
    assert len(out) == 1 and isinstance(out[0], Rejected)


def test_json_outside_the_grid_is_rejected_not_clamped():
    (out,), _ = parsed('{"action": "click", "x": 1200, "y": 5}')
    assert isinstance(out, Rejected) and "outside" in out.reason


def test_unfinished_json_never_runs_and_does_not_swallow_a_fenced_reply():
    out, p = parsed('```json\n{"action": "click", "x": 81\n```\nclick 500 500\n')
    assert [c.raw for c in out] == [f"click {W // 2} {H // 2} left"] and p.prose
    out, p = parsed('{"action": "click", "x": 819, "y": 20')
    assert out == [] and p.prose and not p.pending


def test_a_bare_location_is_not_clicked_and_the_model_is_told_why():
    model = Model(NORM1000, fence('{"point_2d": [819, 201]}'), "click 819 201\n")
    _, downs, _ = run(model)
    assert "write one line" in model.prompts[1]
    assert len(downs) == 1 and inside(*downs[0])  # only the second reply clicked


@pytest.mark.parametrize("space", [PIXELS, NORM1000, RESIZED])
@pytest.mark.parametrize("form", ["click {x} {y}", '```json\n[{{"point_2d": [{x}, {y}], "label": "Cancel"}}]\n```'])
def test_the_grounder_finds_the_button_in_every_space(space, form):
    x, y = px_to_space(714, 115, W, H, space)
    g = ProviderGrounder.__new__(ProviderGrounder)
    g.provider, g.calls, g.input_tokens, g.output_tokens = Model(space, form.format(x=x, y=y)), 0, 0, 0
    found = asyncio.run(g.locate("Cancel", Frame(picture(), W, H, 0.0)))
    assert found and inside(*found)
    assert (g.provider.images[0][0].width, g.provider.images[0][0].height) == (
        resized_size(W, H) if space == RESIZED else (W, H)
    )


# --------------------------------------------------- no real screen capture
def test_blank_pictures_are_told_from_screens():
    for color in ("black", "white", (217, 217, 217)):
        buf = BytesIO()
        Image.new("RGB", (W, H), color).save(buf, "JPEG", quality=70)
        assert is_blank(Image.open(buf))
    assert is_blank(Image.new("L", (9, 9), 40)) and not is_blank(Image.open(BytesIO(picture())))


@pytest.mark.parametrize("line", ["click 5 5", "click 5 5 right", "double 5 5", "drag 5 5 9 9", "hold mouse"])
def test_nothing_is_clicked_without_a_real_capture(line):
    cmd = parse_line(line, width=W, height=H)
    real, blank = Frame(picture(), W, H, 0.0, display=DISPLAY), Frame(b"", W, H, 0.0, display=DISPLAY)
    blank.meta["blank"] = True
    assert capture_refusal(cmd, real) is None
    for frame in (None, blank, Frame(picture(), W, H, 0.0)):  # none, blank, not tied to a display
        backend = DryRunBackend()
        res = asyncio.run(Executor(backend, SessionClock(), live=True).execute(cmd, frame))
        assert res.error.startswith(NO_CAPTURE) and not backend.posted and not res.injected


@pytest.mark.parametrize("line", ["release mouse", "press return", 'type "a"', "scroll 5 5 0 9", "move 5 5"])
def test_lines_that_press_no_mouse_button_are_not_refused(line):
    assert capture_refusal(parse_line(line, width=W, height=H), None) is None


def test_a_dry_run_on_a_blank_picture_still_shows_its_plan():
    # "See it work first" runs on gray frames and posts nothing.
    _, downs, _ = run(Model(NORM1000, "click 500 500\n"), meta={"blank": True})
    assert len(downs) == 1  # recorded by the dry-run backend


def test_a_live_run_on_a_blank_picture_clicks_nothing():
    result, downs, _ = run(Model(NORM1000, "click 500 500\n"), meta={"blank": True}, live=True)
    assert downs == [] and result.status != "done"


def test_the_capturer_marks_a_blank_grab():
    class Grab:
        name = "test"

        def __init__(self, *images):
            self.images = list(images)

        def grab(self, display, max_edge):
            return self.images.pop(0)

    grabs = Grab(Image.new("RGB", (W, H)), Image.open(BytesIO(picture())))
    c = Capturer(grabs, DISPLAY, SessionClock())
    assert c.capture_once().meta.get("blank") is True
    assert "blank" not in c.capture_once().meta


@pytest.mark.parametrize("mode", ["background", "drive"])
def test_a_session_sends_no_click_on_a_blank_frame(monkeypatch, mode):
    # Over the wire: the app gets no click line for a gray frame, and does get
    # it once a real picture has arrived.
    from brain_host import as_brain_host
    from test_background_recovery import planner
    from test_server import HEADER, ack, client, send, until

    as_brain_host(monkeypatch, "macos")
    planner(monkeypatch, [["click 10 10"]], [])
    gray = BytesIO()
    Image.new("RGB", (W, H), (217, 217, 217)).save(gray, "JPEG")

    async def go(jpeg):
        async with client(mode, platform="macos", drive_consent=True) as (ws, s):
            s.cfg.provider = "openrouter:test/planner"
            await ws.send(HEADER.pack(1, 9.0, 99) + jpeg)
            while s.ring.newest().width != W:
                await asyncio.sleep(0.01)
            await send(ws, "input.text.append", text="press the button")
            if s.ring.newest().meta.get("blank"):
                # until() also fails if any computer.commands is sent first
                return json.dumps(await until(ws, "task.updated", state="stopped"))
            cmd = (await until(ws, "computer.commands"))["cmds"][0]
            await ack(ws, cmd)
            return cmd["line"]

    assert "no picture of the screen" in asyncio.run(go(gray.getvalue()))
    assert asyncio.run(go(picture())).startswith("click")
