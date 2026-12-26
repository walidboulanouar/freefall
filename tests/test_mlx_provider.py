"""`mlx:<model>`: a vision model on this Mac's GPU through mlx_vlm.server.

It speaks the OpenAI Chat Completions format, so the adapter is the one for
OpenAI-compatible servers. What is tested here is what `mlx:` adds: the screen
goes to a literal loopback address only (no other host, no proxy, no redirect,
no key), each line runs while the model still writes, and a stop closes the
connection, so the server stops generating.

Offline: a stand-in for mlx_vlm.server on 127.0.0.1 that replays the frames
v0.8.6 sends. No GPU, no weights.
"""

import asyncio
import json
from contextlib import asynccontextmanager, suppress

import pytest

from freefall.cli import _local_servers
from freefall.commands import NORM1000, coordinate_space
from freefall.config import Config
from freefall.providers import _http, get_provider
from freefall.providers.base import Frame, Message, ProviderError
from freefall.safety import egress
from test_brain import _clicks, _live

SPEC = "mlx:mlx-community/Qwen3-VL-4B-Instruct-4bit"
MSGS = [Message("system", "sys"), Message("user", "open the report")]
FRAME = Frame(b"\xff\xd8jpeg", 1280, 831, 0.0)
PROXIES = ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy")


@pytest.fixture(autouse=True)
def clean_env(monkeypatch):
    for name in ("FREEFALL_MLX_BASE_URL", "FREEFALL_ALLOW_CLEARTEXT_BASE_URL", *PROXIES):
        monkeypatch.delenv(name, raising=False)


def text(piece, finish=None):
    choice = {"index": 0, "delta": {"content": piece, "role": "assistant"}, "finish_reason": finish}
    return "data: " + json.dumps({"object": "chat.completion.chunk", "choices": [choice]}) + "\n\n"


USAGE = 'data: {"choices": [], "usage": {"prompt_tokens": 1200, "completion_tokens": 9, "total_tokens": 1209}}\n\n'
DONE = "data: [DONE]\n\n"


class Server:
    """Answers each POST with `parts` in turn; an Event among them holds the
    reply until it is set. `gone` is set when the client closes the connection."""

    def __init__(self, parts, status="200 OK", headers=()):
        self.parts, self.status, self.headers = parts, status, headers
        self.requests: list[tuple[str, dict, dict]] = []
        self.gone = asyncio.Event()

    async def handle(self, reader, writer):
        head = (await reader.readuntil(b"\r\n\r\n")).decode()
        first, *rest = head.split("\r\n")
        headers = {k.lower(): v for k, v in (line.split(": ", 1) for line in rest if line)}
        body = await reader.readexactly(int(headers.get("content-length", 0)))
        self.requests.append((first, headers, json.loads(body or b"{}")))
        writer.write(f"HTTP/1.1 {self.status}\r\ncontent-type: text/event-stream; charset=utf-8\r\n".encode())
        writer.write("".join(f"{h}\r\n" for h in self.headers).encode() + b"connection: close\r\n\r\n")

        async def reply():
            for part in self.parts:
                if isinstance(part, asyncio.Event):
                    await part.wait()
                else:
                    writer.write(part.encode())
                    await writer.drain()

        async def client_leaves():
            with suppress(ConnectionError):
                await reader.read()
            self.gone.set()

        jobs = [asyncio.create_task(reply()), asyncio.create_task(client_leaves())]
        await asyncio.wait(jobs, return_when=asyncio.FIRST_COMPLETED)
        for job in jobs:
            job.cancel()
        writer.close()


@asynccontextmanager
async def serving(monkeypatch, *args, **kwargs):
    server = Server(*args, **kwargs)
    listener = await asyncio.start_server(server.handle, "127.0.0.1", 0)
    port = listener.sockets[0].getsockname()[1]
    monkeypatch.setenv("FREEFALL_MLX_BASE_URL", f"http://127.0.0.1:{port}/v1")
    try:
        async with asyncio.timeout(10):
            yield server
    finally:
        listener.close()
        await _http.aclose_all()


async def reply_of(provider):
    return [c async for c in provider.stream(MSGS, images=[FRAME], max_tokens=50)]


# ------------------------------------------------------------------ routing
def test_the_prefix_picks_the_local_server_and_keeps_the_model_id(monkeypatch):
    p = get_provider(SPEC, Config())
    assert (p.name, p.model) == (SPEC, "mlx-community/Qwen3-VL-4B-Instruct-4bit")
    assert p.base_url == "http://127.0.0.1:8080/v1"
    assert coordinate_space(p) == NORM1000
    monkeypatch.setenv("FREEFALL_MLX_BASE_URL", "http://[::1]:9001/v1/")
    assert get_provider(SPEC, Config()).base_url == "http://[::1]:9001/v1"


def test_it_counts_as_local_so_the_other_jobs_stay_on_this_mac_too():
    cfg = Config(provider=SPEC)
    assert egress.is_local("provider", SPEC, cfg)
    egress.keep_local(cfg)
    assert (cfg.decider, cfg.stt) == ("local", "off")


# ----------------------------------------------------------------- loopback
@pytest.mark.parametrize(
    "url",
    [
        "http://192.168.1.20:8080/v1",
        "http://0.0.0.0:8080/v1",
        "https://mlx.example.com/v1",
        "http://localhost:8080/v1",  # a name: /etc/hosts can point it elsewhere
        "http://127.0.0.1.example.com:8080/v1",
        "http://user:pw" + "@127.0.0.1:8080/v1",
        "ftp://127.0.0.1/v1",
    ],
)
def test_any_other_address_is_refused_before_a_frame_exists(monkeypatch, url):
    monkeypatch.setenv("FREEFALL_ALLOW_CLEARTEXT_BASE_URL", "1")  # never loosens this rule
    monkeypatch.setenv("FREEFALL_MLX_BASE_URL", url)
    with pytest.raises(ValueError, match="the MLX server"):
        get_provider(SPEC, Config())
    assert not egress.is_local("provider", SPEC, Config())
    status = dict(asyncio.run(_local_servers(Config())))  # doctor does not call it either
    assert status["mlx"].startswith("misconfigured: the MLX server")


def test_a_config_file_address_gets_the_same_check():
    cfg = Config()
    cfg.base_urls["mlx"] = "http://10.0.0.5:8080/v1"
    with pytest.raises(ValueError, match="must listen on 127.0.0.1"):
        get_provider(SPEC, cfg)


def test_a_redirect_is_refused_not_followed(monkeypatch):
    async def go():
        async with serving(monkeypatch, [text("click 1 1\n"), DONE]) as target:
            to = Config().base_url("mlx") + "/chat/completions"
            bounce = {"status": "307 Temporary Redirect", "headers": [f"location: {to}"]}
            async with serving(monkeypatch, [], **bounce) as first:
                with pytest.raises(ProviderError, match="HTTP 307 from 127.0.0.1: redirect refused"):
                    await reply_of(get_provider(SPEC, Config()))
                assert len(first.requests) == 1 and target.requests == []

    asyncio.run(go())


def test_proxy_settings_are_ignored_and_no_key_is_sent(monkeypatch):
    for name in PROXIES:
        monkeypatch.setenv(name, "http://127.0.0.1:9")  # nothing listens there
    monkeypatch.setenv("OPENAI_COMPATIBLE_API_KEY", "meant-for-another-server")

    async def go():
        async with serving(monkeypatch, [text("click 1 1\n"), DONE]) as server:
            assert await reply_of(get_provider(SPEC, Config())) == ["click 1 1\n"]
            ((_, headers, _),) = server.requests
            assert "authorization" not in headers

    asyncio.run(go())


# ---------------------------------------------------------------- streaming
def test_the_request_and_the_reply_format(monkeypatch):
    parts = [": keepalive\n\n", text(""), text("click 500 "), ": keepalive\n\n", text("250\n", "stop"), USAGE, DONE]

    async def go():
        async with serving(monkeypatch, parts) as server:
            p = get_provider(SPEC, Config())
            assert await reply_of(p) == ["click 500 ", "250\n"]
            assert (p.timing.input_tokens, p.timing.output_tokens, p.timing.truncated) == (1200, 9, False)
            ((line, _, body),) = server.requests
            assert line.startswith("POST /v1/chat/completions ")
            assert body["model"] == "mlx-community/Qwen3-VL-4B-Instruct-4bit" and body["stream"] is True
            picture, words = body["messages"][-1]["content"]
            assert picture["image_url"]["url"] == FRAME.data_url()  # the frame as captured, not resized again
            assert words == {"type": "text", "text": "open the report"}

    asyncio.run(go())


def test_an_error_event_in_the_stream_is_the_models_failure(monkeypatch):
    async def go():
        parts = ['data: {"error": {"message": "out of memory", "type": "server_error"}}\n\n']
        async with serving(monkeypatch, parts):
            with pytest.raises(ProviderError, match="mlx error: out of memory"):
                await reply_of(get_provider(SPEC, Config()))

    asyncio.run(go())


def test_each_line_runs_while_the_model_still_writes(monkeypatch):
    """The second line is held back until the first click was posted: a brain
    that waited for the whole reply would never get it."""

    async def go():
        clicked = asyncio.Event()
        parts = [text("click 500 "), text("500\ncli"), clicked, text("ck 250 250\n"), USAGE, DONE]
        async with serving(monkeypatch, parts):
            brain, _, backend, _ = _live("", max_turns=1)
            brain.provider = get_provider(SPEC, Config())
            brain.space = coordinate_space(brain.provider)
            post = backend.post

            def posted(event, *a, **kw):
                clicked.set()
                return post(event, *a, **kw)

            monkeypatch.setattr(backend, "post", posted)
            result = await brain.run("open the report")
            assert result.commands == 2 and _clicks(backend) == 2

    asyncio.run(go())


# --------------------------------------------------------------------- stop
def test_a_cancel_mid_stream_closes_the_connection(monkeypatch):
    async def go():
        async with serving(monkeypatch, [text("click 1 1\n"), asyncio.Event()]) as server:
            got, first = [], asyncio.Event()

            async def read():
                async for chunk in get_provider(SPEC, Config()).stream(MSGS, images=[FRAME]):
                    got.append(chunk)
                    first.set()

            task = asyncio.create_task(read())
            await first.wait()
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)
            await server.gone.wait()
            assert task.cancelled() and got == ["click 1 1\n"]

    asyncio.run(go())


def test_closing_the_stream_between_chunks_closes_the_connection(monkeypatch):
    async def go():
        async with serving(monkeypatch, [text("click 1 1\n"), asyncio.Event()]) as server:
            stream = get_provider(SPEC, Config()).stream(MSGS, images=[FRAME])
            assert await anext(stream) == "click 1 1\n"
            await stream.aclose()
            await server.gone.wait()

    asyncio.run(go())
