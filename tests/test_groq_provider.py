"""Offline tests for Groq provider defaults, 429 pacing/fail-fast, square framing,
qwen3.8 norm1000 mapping, and compact acting-mode overlay prompt."""

from __future__ import annotations

import asyncio
import base64
import json
from io import BytesIO

import httpx
import pytest
from PIL import Image

from freefall.brain.prompt import COMPACT_DRAW_SECTION, DRAW_SECTION, system_prompt
from freefall.commands import NORM1000, model_space
from freefall.config import DEFAULT_BASE_URLS, DEFAULT_KEY_ENVS, Config
from freefall.providers import _http, get_provider
from freefall.providers import groq as groq_mod
from freefall.providers.base import Message, ProviderError
from freefall.types import Frame


def _make_jpeg(w: int, h: int, color=(20, 120, 220)) -> bytes:
    im = Image.new("RGB", (w, h), color)
    buf = BytesIO()
    im.save(buf, format="JPEG", quality=90)
    return buf.getvalue()


def _sse(events: list[dict]) -> httpx.Response:
    body = "".join(f"data: {json.dumps(e)}\n\n" for e in events) + "data: [DONE]\n\n"
    return httpx.Response(200, content=body.encode(), headers={"content-type": "text/event-stream"})


@pytest.fixture(autouse=True)
def _clean_buckets():
    groq_mod.reset_buckets()
    yield
    groq_mod.reset_buckets()


def test_config_and_registry_expose_groq(monkeypatch):
    assert DEFAULT_KEY_ENVS["groq"] == ["GROQ_API_KEY"]
    assert DEFAULT_BASE_URLS["groq"] == "https://api.groq.com/openai/v1"
    monkeypatch.setenv("GROQ_API_KEY", "test-groq-key")
    p = get_provider("groq:qwen/qwen3.8-27b", Config())
    assert p.name == "groq:qwen/qwen3.8-27b"
    assert p.base_url == "https://api.groq.com/openai/v1"
    assert p.coordinate_space == NORM1000


@pytest.mark.parametrize(
    "url, expected",
    [
        ("https://api.groq.com/openai/v1", True),
        ("https://groq.com/openai/v1", True),
        ("https://API.GROQ.COM./openai/v1", True),
        ("https://api.notgroq.com/v1", False),
        ("https://groq.com.example.com/v1", False),
        ("", False),
        ("http://[::1", False),
    ],
)
def test_is_groq_url(url, expected):
    assert groq_mod.is_groq_url(url) is expected


@pytest.mark.parametrize(
    "raw, expected",
    [
        ("26.392s", 26.392),
        ("1m5s", 65.0),
        ("14m 24.5s", 864.5),
        ("500ms", 0.5),
        ("1h2m3s", 3723.0),
        ("12.5", 12.5),
        ("0s", 0.0),
        ("inf", None),
        ("nan", None),
        (None, None),
        ("", None),
        ("-5s", None),
        ("-1", None),
        ("10x", None),
        ("1mfoo", None),
    ],
)
def test_parse_duration(raw, expected):
    got = groq_mod.parse_duration(raw)
    if expected is None:
        assert got is None
    else:
        assert got == pytest.approx(expected)


@pytest.mark.parametrize(
    "model, expected",
    [
        ("qwen/qwen3.8-27b", NORM1000),
        ("qwen3.5-vl", NORM1000),
        ("qwen3-vl:8b", NORM1000),
        ("holo-3.1", NORM1000),
    ],
)
def test_model_space_recognizes_qwen3x(model, expected):
    assert model_space(model) == expected


def test_should_fail_fast_on_daily_quota_and_long_wait():
    body_rpd = b'{"error":{"message":"Rate limit reached (RPD). Please try again in 14m24s."}}'
    fail, wait = groq_mod.should_fail_fast_429(httpx.Headers({}), body_rpd)
    assert fail is True
    assert wait == pytest.approx(14 * 60 + 24 + groq_mod.RETRY_CUSHION_S)

    body_tpd = b'{"error":{"message":"tokens per day limit reached"}}'
    fail, wait = groq_mod.should_fail_fast_429(
        httpx.Headers({"x-ratelimit-reset-requests": "2h10m"}),
        body_tpd,
    )
    assert fail is True
    assert wait == pytest.approx(2 * 3600 + 10 * 60 + groq_mod.RETRY_CUSHION_S)

    body_short = b'{"error":{"message":"Please try again in 1m5s."}}'
    fail, wait = groq_mod.should_fail_fast_429(httpx.Headers({}), body_short)
    assert fail is True
    assert wait == pytest.approx(65.0 + groq_mod.RETRY_CUSHION_S)

    body_transient = b'{"error":{"message":"Please try again in 2.5s."}}'
    fail, wait = groq_mod.should_fail_fast_429(httpx.Headers({}), body_transient)
    assert fail is False
    assert wait == pytest.approx(2.5 + groq_mod.RETRY_CUSHION_S)


def test_rate_bucket_itpm_gap_and_multi_image_pacing():
    b = groq_mod.RateBucket()
    b.update(
        httpx.Headers(
            {
                "x-ratelimit-limit-tokens": "30000",
                "x-ratelimit-remaining-tokens": "20500",
                "x-ratelimit-reset-tokens": "30s",
            }
        )
    )
    # TPM says 20,500 left, but ITPM limit is 10,000 -> gap is 20,000, so only 500 ITPM left.
    b.learn_from_429(b"Limit 10000, Used 9500, Requested 3100", num_images=1)
    assert b.learned_itpm_limit == 10000
    assert b.learned_req_tokens == 3100
    wait = b.wait_needed(groq_mod._estimate_tokens(b, 2))
    assert wait > 0
    # Text-only calls pace against TPM, not the ITPM gap.
    assert b.wait_needed(groq_mod._estimate_tokens(b, 0), has_images=False) == 0.0
    # Daily or text-only 429 bodies must not overwrite learned ITPM limits.
    b2 = groq_mod.RateBucket()
    b2.learn_from_429(b"Limit 100000, Used 99900, Requested 500 tokens per day (TPD)", num_images=1)
    b2.learn_from_429(b"Limit 5000, Used 4900, Requested 600", num_images=0)
    assert b2.learned_itpm_limit == 0
    assert groq_mod.format_duration_short(float("inf")) == "unknown"


def test_to_square_frame_resize_and_dark_gray_pad():
    src = Frame(_make_jpeg(640, 320, color=(255, 0, 0)), 640, 320, 1.5, seq=7, label="screen", meta={"k": "v"})
    sq = groq_mod.to_square_frame(src, size=768, pad=False)
    assert (sq.width, sq.height) == (768, 768)
    assert sq.seq == 7 and sq.t == 1.5 and sq.meta == {"k": "v"} and sq.label == "screen"
    assert (src.width, src.height) == (640, 320)  # original not mutated
    with Image.open(BytesIO(sq.jpeg)) as im:
        assert im.size == (768, 768)
        r, g, b = im.getpixel((384, 10))
        assert r > 200 and g < 60 and b < 60

    crop = Frame(_make_jpeg(640, 160, color=(0, 200, 0)), 640, 160, 2.0, label="inspect 0 0 640 160")
    padded = groq_mod.to_square_frame(crop, size=768, pad=True)
    assert (padded.width, padded.height) == (768, 768)
    with Image.open(BytesIO(padded.jpeg)) as im:
        assert im.size == (768, 768)
        # Top letterbox border is dark gray (48, 48, 48)
        top = im.getpixel((384, 10))
        assert all(abs(c - 48) < 12 for c in top)
        # Center holds the resized green crop
        mid = im.getpixel((384, 384))
        assert mid[1] > 150 and mid[0] < 60

    # Corrupt bytes fall back safely to original Frame
    bad = Frame(b"not-a-jpeg", 100, 50, 0.0)
    assert groq_mod.to_square_frame(bad) is bad


def test_compact_draw_section_only_when_enabled_in_acting_mode():
    default = system_prompt()
    assert DRAW_SECTION in default and COMPACT_DRAW_SECTION not in default

    compact = system_prompt(compact_draw=True)
    assert COMPACT_DRAW_SECTION in compact and DRAW_SECTION not in compact
    assert 'answer "text"' in compact
    assert len(compact) < len(default)

    guide = system_prompt(guide=True, compact_draw=True)
    assert COMPACT_DRAW_SECTION not in guide
    assert 'answer "text"' in guide

    no_draw = system_prompt(draw=False, compact_draw=True)
    assert COMPACT_DRAW_SECTION not in no_draw and DRAW_SECTION not in no_draw


def test_groq_stream_retries_transient_429_and_squares_images(monkeypatch):
    seen_payloads: list[dict] = []
    sleeps: list[float] = []
    calls = 0

    def handler(req: httpx.Request) -> httpx.Response:
        nonlocal calls
        calls += 1
        seen_payloads.append(json.loads(req.content))
        if calls == 1:
            return httpx.Response(
                429,
                content=b'{"error":{"message":"Please try again in 500ms."}}',
                headers={"content-type": "application/json"},
            )
        return _sse(
            [
                {"choices": [{"delta": {"content": "done "}}]},
                {
                    "choices": [{"delta": {"content": '"ok"\n'}}],
                    "usage": {"prompt_tokens": 120, "completion_tokens": 5},
                },
            ]
        )

    async def fake_sleep(s: float) -> None:
        sleeps.append(s)

    c = httpx.AsyncClient(transport=httpx.MockTransport(handler))
    monkeypatch.setattr(_http, "client", lambda base_url="": c)
    monkeypatch.setattr(asyncio, "sleep", fake_sleep)
    monkeypatch.setenv("GROQ_API_KEY", "test-key")

    p = get_provider("groq:qwen/qwen3.8-27b", Config())
    frame = Frame(_make_jpeg(640, 360), 640, 360, 0.0)

    async def go():
        return [d async for d in p.stream([Message("user", "hi")], images=[frame], max_tokens=64)]

    out = "".join(asyncio.run(go()))
    assert out == 'done "ok"\n'
    assert calls == 2
    assert sleeps == [pytest.approx(0.5 + groq_mod.RETRY_CUSHION_S)]
    assert p.timing.input_tokens == 120 and p.timing.output_tokens == 5

    # Verify the sent image was resized to 768x768
    img_url = seen_payloads[0]["messages"][-1]["content"][0]["image_url"]["url"]
    raw_jpg = base64.b64decode(img_url.split(",", 1)[1])
    with Image.open(BytesIO(raw_jpg)) as im:
        assert im.size == (768, 768)


def test_groq_stream_fails_fast_on_rpd_without_retry(monkeypatch):
    calls = 0

    def handler(req: httpx.Request) -> httpx.Response:
        nonlocal calls
        calls += 1
        return httpx.Response(
            429,
            content=b'{"error":{"message":"Rate limit reached (RPD). Please try again in 3h10m."}}',
            headers={"content-type": "application/json"},
        )

    c = httpx.AsyncClient(transport=httpx.MockTransport(handler))
    monkeypatch.setattr(_http, "client", lambda base_url="": c)
    monkeypatch.setenv("GROQ_API_KEY", "test-key")

    p = get_provider("groq:qwen/qwen3.8-27b", Config())

    async def go():
        return [d async for d in p.stream([Message("user", "hi")], max_tokens=64)]

    with pytest.raises(ProviderError) as exc:
        asyncio.run(go())
    assert calls == 1
    assert exc.value.status == 429
    assert "3h10m" in str(exc.value)
