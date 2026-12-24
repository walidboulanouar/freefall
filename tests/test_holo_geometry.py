import hashlib
from io import BytesIO

import pytest
from PIL import Image, ImageDraw

from freefall.commands import NORM1000, PIXELS, Command, Rejected, coordinate_space, normalized_point, parse_all
from freefall.config import Config
from freefall.holo_geometry import score_normalized_reply
from freefall.providers import get_provider


@pytest.mark.parametrize(
    "spec",
    [
        "ollama:hf.co/Hcompany/Holo-3.1-35B-A3B-GGUF:Q4_K_M",
        "ollama:hf.co/Hcompany/Holo4-35B-A3B-GGUF:Q4_K_M",
        "ollama:hf.co/Hcompany/Holo4-35B-A3B-GGUF:q4_k_m.gguf",
    ],
)
def test_exact_holo_tags_use_same_grid_and_endpoint(spec):
    space = coordinate_space(get_provider(spec, Config()), "auto")
    assert space == NORM1000
    [edge] = parse_all("click 1000 1000", width=1920, height=1080, space=space)
    assert isinstance(edge, Command) and (edge.args["x"], edge.args["y"]) == (1919, 1079)
    [outside] = parse_all("click 1001 1000", width=1920, height=1080, space=space)
    assert isinstance(outside, Rejected)


@pytest.mark.parametrize("model", ["holo4", "holo4-35b-a3b-gguf", "custom/Holo4-35B-A3B-GGUF"])
def test_unknown_aliases_do_not_change_convention(model):
    assert coordinate_space(get_provider(f"ollama:{model}", Config()), "auto") == PIXELS


@pytest.fixture
def synthetic_calculator():
    # Explicit non-regression geometry, not captured from or scored against
    # the real Calculator app. Centre maps exactly even at 2x scale.
    width, height = 640, 480
    bounds = 288, 304, 352, 368
    fixture = Image.new("RGB", (width, height), "#202020")
    paint = ImageDraw.Draw(fixture)
    x0, y0, x1, y1 = bounds
    paint.rounded_rectangle((x0, y0, x1 - 1, y1 - 1), radius=5, fill="#ff9200")
    paint.text((x0 + 29, y0 + 25), "+", fill="#ffffff")
    f = BytesIO()
    fixture.save(f, format="PNG")
    image = f.getvalue()
    return dict(
        image=image, expected_sha256=hashlib.sha256(image).hexdigest(), width=width, height=height, bounds=bounds
    )


def test_synthetic_calculator_exact_hit_and_half_open_bounds(synthetic_calculator):
    assert score_normalized_reply('{"x":500,"y":700}', **synthetic_calculator) == ((320, 336), True)
    assert score_normalized_reply('{"x":550,"y":700}', **synthetic_calculator) == ((352, 336), False)


@pytest.mark.parametrize(
    "reply",
    [
        '{"x":-1,"y":500}',
        '{"x":1001,"y":500}',
        '{"x":500.0,"y":500}',
        '{"x":true,"y":500}',
        '{"x":500,"y":500,"x":1}',
        '{"x":500,"y":500,"click":true}',
        '{"x":500,"y":500}\n{"x":1,"y":1}',
        'leading prose {"x":500,"y":500}',
    ],
)
def test_invalid_or_ambiguous_reply_never_scores(reply, synthetic_calculator):
    with pytest.raises(ValueError):
        score_normalized_reply(reply, **synthetic_calculator)


@pytest.mark.parametrize(
    "field, value",
    [
        ("expected_sha256", "a" * 64),
        ("width", 639),
        ("height", True),
        ("height", 0),
        ("bounds", (0, 0, 641, 480)),
    ],
)
def test_stale_frame_wrong_dimensions_or_off_image_bounds_never_score(field, value, synthetic_calculator):
    with pytest.raises(ValueError):
        score_normalized_reply('{"x":500,"y":700}', **(synthetic_calculator | {field: value}))


@pytest.mark.parametrize("dimension", [0, -1, 1920.0, True, None])
def test_invalid_image_dimensions_are_refused(dimension):
    with pytest.raises(ValueError):
        normalized_point(500, 500, 1280, dimension)


@pytest.mark.parametrize(
    "spec",
    [
        "ollama:hf.co/Hcompany/Holo-3.1-35B-A3B-GGUF:Q4_K_M",
        "ollama:hf.co/Hcompany/Holo4-35B-A3B-GGUF:Q4_K_M",
    ],
)
def test_live_grounding_and_planner_share_the_exact_grid(spec):
    import asyncio

    from freefall.live.resolve import ProviderGrounder
    from freefall.types import Frame

    g = ProviderGrounder(spec, Config())

    async def stub(messages, *, images, max_tokens):
        assert "0-1000 grid" in messages[-1].content
        assert images == [frame]
        assert max_tokens > 0
        yield "click 1000 1000"

    frame = Frame(b"synthetic", 1920, 1080, 0)
    g.provider.stream = stub  # no local or remote inference
    assert asyncio.run(g.locate("Add", frame)) == normalized_point(1000, 1000, 1920, 1080)
