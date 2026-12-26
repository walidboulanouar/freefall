"""Groq-specific hardening for OpenAI-compatible Chat Completions endpoints.

Applies automatically whenever a provider talks to ``groq.com`` / ``*.groq.com``
(via ``groq:<model>`` or ``openai-compatible:<model>`` with a Groq base URL):

1. Compound ``h``/``m``/``s``/``ms`` duration parsing for ``try again in ...``
   and ``x-ratelimit-reset-*`` headers.
2. Daily-quota (RPD/TPD) and long-wait fail-fast so callers do not waste retries
   or stall for minutes when a daily limit is exhausted.
3. Per-(base_url, model) token/request bucket pacing with ``learn_from_429`` so
   image-heavy turns respect Groq's lower ITPM ceiling when it sits below TPM.
4. Square ``768x768`` JPEG (q=85) framing for Qwen3.x vision models on
   non-square screenshots (avoiding Groq's non-square vision duplication/Y
   distortion); ``inspect`` zoom crops use aspect-preserving dark-gray padding.
"""

from __future__ import annotations

import asyncio
import json
import math
import re
import time
from dataclasses import dataclass
from io import BytesIO
from typing import AsyncIterator, Sequence
from urllib.parse import urlsplit

import httpx

from ..redact import redact_provider_text
from . import _http
from ._http import DONE, _safe_error_text, _sse_data, finish_later, model_not_found_hint
from .base import Frame, Message, ProviderError, StreamTiming, parse_retry_after

SQUARE_SIZE = 768
SQUARE_JPEG_QUALITY = 85
MAX_429_RETRIES = 3
MAX_RETRY_WAIT_S = 45.0
RETRY_CUSHION_S = 0.75
EST_PER_IMAGE_TOKENS = 2900
EST_TEXT_TOKENS = 600
PAD_RGB = (48, 48, 48)

_DURATION_PART = re.compile(r"(\d+(?:\.\d+)?)(ms|h|m|s)")
_TRY_AGAIN = re.compile(r"try again in\s+((?:\d+(?:\.\d+)?\s*(?:ms|h|m|s)\s*)+)", re.I)
_DAILY_LIMIT_RE = re.compile(r"requests per day|\(RPD\)|tokens per day|\(TPD\)", re.I)
_ITPM_RE = re.compile(r"Limit\s+(\d+),\s*Used\s+(\d+),\s*Requested\s+(\d+)", re.I)


def is_groq_url(base_url: str) -> bool:
    """True when ``base_url`` targets ``groq.com`` or a subdomain of it."""
    if not base_url:
        return False
    try:
        host = (urlsplit(base_url).hostname or "").lower().rstrip(".")
    except ValueError:
        return False
    return host == "groq.com" or host.endswith(".groq.com")


def parse_duration(value: str | None) -> float | None:
    """Parse durations like ``26.392s``, ``1m5s``, ``14m 24.5s``, ``500ms``,
    ``1h2m3s``, or plain seconds into float seconds (or ``None`` if invalid)."""
    if not value:
        return None
    s = re.sub(r"\s+", "", value.strip().lower())
    try:
        n = float(s)
        return n if math.isfinite(n) and n >= 0 else None
    except ValueError:
        pass
    total = 0.0
    pos = 0
    for m in _DURATION_PART.finditer(s):
        if m.start() != pos:
            return None
        amount = float(m.group(1))
        unit = m.group(2)
        if unit == "ms":
            total += amount / 1000.0
        elif unit == "s":
            total += amount
        elif unit == "m":
            total += amount * 60.0
        elif unit == "h":
            total += amount * 3600.0
        pos = m.end()
    return total if pos == len(s) and pos > 0 else None


def retry_wait_raw(headers: httpx.Headers, body: bytes) -> tuple[float | None, bool]:
    """Return ``(raw_wait_seconds_or_None, is_daily_quota)`` from a 429 response."""
    text = body.decode("utf-8", "replace")
    daily = bool(_DAILY_LIMIT_RE.search(text))
    ra = parse_retry_after(headers.get("retry-after"))
    if ra is not None:
        return ra + RETRY_CUSHION_S, daily
    m = _TRY_AGAIN.search(text)
    if m:
        parsed = parse_duration(m.group(1))
        if parsed is not None:
            return parsed + RETRY_CUSHION_S, daily
    rst = parse_duration(headers.get("x-ratelimit-reset-tokens"))
    if rst is not None and not daily:
        return max(2.0, rst * 0.5 + RETRY_CUSHION_S), daily
    rst_req = parse_duration(headers.get("x-ratelimit-reset-requests"))
    if rst_req is not None and daily:
        return rst_req + RETRY_CUSHION_S, True
    return None, daily


def should_fail_fast_429(headers: httpx.Headers, body: bytes) -> tuple[bool, float]:
    """Return ``(should_fail_fast, wait_s)``.

    Fails fast on daily quota exhaustion (RPD/TPD) or when the advertised wait
    exceeds ``MAX_RETRY_WAIT_S``.
    """
    raw, daily = retry_wait_raw(headers, body)
    if daily:
        return True, raw or 0.0
    if raw is not None and raw > MAX_RETRY_WAIT_S:
        return True, raw
    return False, min(MAX_RETRY_WAIT_S, raw if raw is not None else 10.0)


def format_duration_short(seconds: float) -> str:
    if not math.isfinite(seconds):
        return "unknown"
    s = max(0, int(round(seconds)))
    if s >= 3600:
        h, rem = divmod(s, 3600)
        m = rem // 60
        return f"{h}h{m}m" if m else f"{h}h"
    if s >= 60:
        m, rem = divmod(s, 60)
        return f"{m}m{rem}s" if rem else f"{m}m"
    return f"{s}s"


def to_square_frame(frame: Frame, size: int = SQUARE_SIZE, *, pad: bool = False) -> Frame:
    """Resize a frame to a square JPEG without mutating the original ``Frame``.

    Groq's Qwen3.8 vision encoder duplicates elements and corrupts Y on
    non-square screenshots. Full screenshots are resized directly to ``size x size``
    to preserve normalized 0-1000 coordinates on both axes; ``inspect`` zoom
    crops pass ``pad=True`` for aspect-preserving dark-gray letterboxing.
    """
    if frame.width == size and frame.height == size:
        return frame
    try:
        from PIL import Image

        with Image.open(BytesIO(frame.jpeg)) as im:
            rgb = im.convert("RGB")
            if pad:
                scale = min(size / max(1, rgb.width), size / max(1, rgb.height))
                nw, nh = max(1, round(rgb.width * scale)), max(1, round(rgb.height * scale))
                resized = rgb.resize((nw, nh), Image.Resampling.LANCZOS)
                sq = Image.new("RGB", (size, size), PAD_RGB)
                sq.paste(resized, ((size - nw) // 2, (size - nh) // 2))
            else:
                sq = rgb.resize((size, size), Image.Resampling.LANCZOS)
            buf = BytesIO()
            sq.save(buf, format="JPEG", quality=SQUARE_JPEG_QUALITY)
            return Frame(
                buf.getvalue(),
                size,
                size,
                frame.t,
                seq=frame.seq,
                display=frame.display,
                changed=frame.changed,
                diff=frame.diff,
                label=frame.label,
                meta=dict(frame.meta),
            )
    except Exception:
        return frame


@dataclass
class RateBucket:
    """Tracks Groq TPM/ITPM/RPD headers and learned 429 image-token limits."""

    remaining_tokens: int | None = None
    limit_tokens: int | None = None
    reset_at: float = 0.0
    updated_at: float = 0.0
    remaining_requests: int | None = None
    limit_requests: int | None = None
    req_reset_at: float = 0.0
    learned_req_tokens: int = 0
    learned_itpm_limit: int = 0

    def learn_from_429(self, body: bytes, num_images: int) -> None:
        text = body.decode("utf-8", "replace")
        if num_images <= 0 or _DAILY_LIMIT_RE.search(text):
            return
        m = _ITPM_RE.search(text)
        if not m:
            return
        lim, _used, req = int(m.group(1)), int(m.group(2)), int(m.group(3))
        if num_images == 1 and req > 0:
            self.learned_req_tokens = max(self.learned_req_tokens, req)
        if lim > 0:
            self.learned_itpm_limit = lim if not self.learned_itpm_limit else min(self.learned_itpm_limit, lim)

    def update(self, headers: httpx.Headers) -> None:
        now = time.monotonic()
        lim_raw = headers.get("x-ratelimit-limit-tokens")
        rem_raw = headers.get("x-ratelimit-remaining-tokens")
        rst_raw = headers.get("x-ratelimit-reset-tokens")
        if lim_raw is not None:
            try:
                self.limit_tokens = int(float(lim_raw))
            except ValueError:
                pass
        if rem_raw is not None:
            try:
                self.remaining_tokens = int(float(rem_raw))
            except ValueError:
                pass
        rst = parse_duration(rst_raw)
        if rst is not None:
            self.reset_at = now + rst
        rlim_raw = headers.get("x-ratelimit-limit-requests")
        rrem_raw = headers.get("x-ratelimit-remaining-requests")
        rrst_raw = headers.get("x-ratelimit-reset-requests")
        if rlim_raw is not None:
            try:
                self.limit_requests = int(float(rlim_raw))
            except ValueError:
                pass
        if rrem_raw is not None:
            try:
                self.remaining_requests = int(float(rrem_raw))
            except ValueError:
                pass
        rrst = parse_duration(rrst_raw)
        if rrst is not None:
            self.req_reset_at = now + rrst
        self.updated_at = now

    def daily_exhausted_wait(self) -> float | None:
        now = time.monotonic()
        if self.remaining_requests is not None and self.remaining_requests <= 0:
            if now < self.req_reset_at:
                return self.req_reset_at - now
            self.remaining_requests = None
        return None

    def wait_needed(self, estimated_tokens: int, *, has_images: bool = True) -> float:
        now = time.monotonic()
        if self.remaining_tokens is None:
            return 0.0
        if now >= self.reset_at:
            self.remaining_tokens = None
            return 0.0
        eff_limit = self.limit_tokens or 0
        if has_images and self.learned_itpm_limit > 0 and (eff_limit == 0 or self.learned_itpm_limit < eff_limit):
            # Subtract the gap between TPM and ITPM so image calls wait while ITPM is still full.
            gap = (self.limit_tokens - self.learned_itpm_limit) if self.limit_tokens else 0
            eff_remaining = max(0, self.remaining_tokens - gap)
            eff_limit = self.learned_itpm_limit
        else:
            eff_remaining = self.remaining_tokens
        target = estimated_tokens
        if eff_limit > 0:
            target = min(target, max(1, eff_limit - 100))
        if eff_remaining >= target:
            return 0.0
        rem_reset = max(0.0, self.reset_at - now)
        if eff_limit > 0 and eff_limit > eff_remaining:
            deficit = target - eff_remaining
            used = eff_limit - eff_remaining
            total_window = max(rem_reset, self.reset_at - self.updated_at)
            scaled = (deficit / used) * total_window
            elapsed = max(0.0, now - self.updated_at)
            wait = max(0.0, scaled - elapsed)
            return min(MAX_RETRY_WAIT_S, wait + RETRY_CUSHION_S)
        return min(MAX_RETRY_WAIT_S, rem_reset + RETRY_CUSHION_S)


_BUCKETS: dict[tuple[str, str], RateBucket] = {}


def reset_buckets() -> None:
    """Clear in-memory rate-limit buckets (used by tests)."""
    _BUCKETS.clear()


def _estimate_tokens(bucket: RateBucket, num_images: int) -> int:
    est = EST_TEXT_TOKENS + num_images * EST_PER_IMAGE_TOKENS
    if num_images == 1 and bucket.learned_req_tokens > est:
        est = bucket.learned_req_tokens
    return est


def _prepare_images(model: str, images: Sequence[Frame]) -> Sequence[Frame]:
    if not images or "qwen" not in model.lower():
        return images
    return tuple(to_square_frame(f, SQUARE_SIZE, pad=str(f.label).startswith("inspect ")) for f in images)


async def groq_stream(
    provider,
    messages: list[Message],
    *,
    images: Sequence[Frame] = (),
    max_tokens: int = 800,
) -> AsyncIterator[str]:
    """Stream Chat Completions from Groq with pacing, 429 retry and Qwen square framing."""
    send_images = _prepare_images(provider.model, images)
    bucket = _BUCKETS.setdefault((provider.base_url, provider.model), RateBucket())

    daily_wait = bucket.daily_exhausted_wait()
    if daily_wait is not None and daily_wait > MAX_RETRY_WAIT_S:
        raise ProviderError(
            f"Groq daily quota reached for {provider.model}; resets in ~{format_duration_short(daily_wait)}.",
            status=429,
            retry_after=daily_wait,
        )

    proactive_wait = bucket.wait_needed(_estimate_tokens(bucket, len(send_images)), has_images=bool(send_images))
    if proactive_wait > 0:
        await asyncio.sleep(proactive_wait)

    url = f"{provider.base_url}/chat/completions"
    headers = provider.headers()
    payload = provider.payload(messages, send_images, max_tokens)
    c = _http.client(provider.base_url)

    for attempt in range(MAX_429_RETRIES + 1):
        provider.timing = StreamTiming()
        resp = await c.send(c.build_request("POST", url, headers=headers, json=payload), stream=True)
        handed_off = False
        try:
            provider.timing.mark_headers()
            bucket.update(resp.headers)
            if resp.status_code == 429:
                body = await resp.aread()
                bucket.learn_from_429(body, len(send_images))
                fail_fast, wait_s = should_fail_fast_429(resp.headers, body)
                if not fail_fast and attempt < MAX_429_RETRIES:
                    await resp.aclose()
                    handed_off = True
                    await asyncio.sleep(wait_s)
                    continue
                detail = _safe_error_text(body)
                if fail_fast and wait_s > 0:
                    text = (
                        f"HTTP 429 from {httpx.URL(url).host}: rate limit reset in "
                        f"~{format_duration_short(wait_s)} ({detail})"
                    )
                else:
                    text = f"HTTP 429 from {httpx.URL(url).host}: {detail}"
                raise ProviderError(
                    text,
                    status=429,
                    retry_after=wait_s
                    if fail_fast and wait_s > 0
                    else parse_retry_after(resp.headers.get("retry-after")),
                )
            if resp.status_code >= 400:
                body = await resp.aread()
                text = f"HTTP {resp.status_code} from {httpx.URL(url).host}: {_safe_error_text(body)}"
                if resp.status_code == 404 and provider.name:
                    text += model_not_found_hint(provider.name)
                raise ProviderError(
                    text,
                    status=resp.status_code,
                    retry_after=parse_retry_after(resp.headers.get("retry-after")),
                )

            lines = resp.aiter_lines()
            pending: list[str] = []
            async for data in _sse_data(resp, lines):
                if data is DONE:
                    handed_off = True
                    finish_later(resp, lines)
                    break
                if data is None:
                    if not pending:
                        continue
                    raw = "\n".join(pending)
                    pending.clear()
                elif pending:
                    pending.append(data)
                    continue
                else:
                    raw = data
                try:
                    ev = json.loads(raw)
                except json.JSONDecodeError as exc:
                    if data is not None and exc.pos == len(raw):
                        pending.append(data)
                    continue
                if not isinstance(ev, dict):
                    continue
                if "error" in ev:
                    err = ev["error"]
                    msg = err.get("message", "") if isinstance(err, dict) else str(err)
                    raise ProviderError(f"{provider.vendor} error: {redact_provider_text(msg)[:200]}")
                for choice in ev.get("choices") or []:
                    delta_text = (choice.get("delta") or {}).get("content")
                    if delta_text:
                        provider.timing.mark_token()
                        yield delta_text
                    if choice.get("finish_reason") == "length":
                        provider.timing.truncated = True
                usage = ev.get("usage")
                if usage:
                    provider.timing.input_tokens = usage.get("prompt_tokens")
                    provider.timing.output_tokens = usage.get("completion_tokens")

            provider.timing.mark_done()
            return
        finally:
            if not handed_off:
                await resp.aclose()
