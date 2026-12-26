"""Tests for privacy-safe control diagnostics when app sessions are offline (#2909)."""

from __future__ import annotations

import asyncio
import json
import sys
from types import SimpleNamespace

import pytest

from freefall.config import Config
from freefall.server import OWNER_APP_ROLE, Hub, _start_windows_control, owner_proof


class _FakeWriter:
    def __init__(self):
        self.data = bytearray()
        self.closed = False

    def write(self, chunk: bytes) -> None:
        self.data.extend(chunk)

    async def drain(self) -> None:
        return None

    def close(self) -> None:
        self.closed = True


class _FakeReader:
    def __init__(self, payload: dict):
        self._line = json.dumps(payload).encode() + b"\n"

    async def readline(self) -> bytes:
        return self._line


async def _query_control(hub: Hub, req: dict, *, token: str | None = None) -> dict:
    writer = _FakeWriter()
    await hub.control(_FakeReader(req), writer, token=token)
    return json.loads(writer.data.decode())


class _FakeWS:
    def __init__(self, messages: list[str], *, path: str = "/v1/session", close_code: int | None = 1000):
        self.request = SimpleNamespace(path=path)
        self._messages = list(messages)
        self.closed: list[tuple[int, str]] = []
        self.sent: list[str] = []
        self.close_code = close_code

    async def recv(self) -> str:
        if not self._messages:
            from websockets.exceptions import ConnectionClosed
            from websockets.frames import Close

            raise ConnectionClosed(Close(self.close_code or 1000, "done"), None)
        return self._messages.pop(0)

    async def send(self, msg: str) -> None:
        self.sent.append(msg)

    async def close(self, code: int = 1000, reason: str = "") -> None:
        self.closed.append((code, reason))

    def __aiter__(self):
        return self

    async def __anext__(self) -> str:
        if not self._messages:
            raise StopAsyncIteration
        return self._messages.pop(0)


def test_control_diagnostics_tracks_awaiting_rejected_and_disconnected():
    async def _run():
        hub = Hub(Config(), owner_token="a" * 32)
        assert await _query_control(hub, {"op": "tasks"}) == {"offline": True}
        diag0 = await _query_control(hub, {"op": "diagnostics"})
        assert diag0 == {
            "value": {
                "sessions": 0,
                "owner_only": True,
                "ever_connected": False,
                "rejected_creates": 0,
                "disconnects": 0,
                "offline_reason": "awaiting_connection",
            }
        }

        # Rejected owner_only session.create
        ws_bad_owner = _FakeWS([json.dumps({"type": "session.create", "data": {}})])
        await hub.websocket(ws_bad_owner)
        assert ws_bad_owner.closed[0][0] == 1008
        diag1 = await _query_control(hub, {"op": "diagnostics"})
        assert diag1["value"]["rejected_creates"] == 1
        assert diag1["value"]["offline_reason"] == "owner_rejected"
        assert diag1["value"]["ever_connected"] is False

        # Malformed session.create
        ws_bad_json = _FakeWS(["not-json"])
        await hub.websocket(ws_bad_json)
        assert ws_bad_json.closed[0][0] == 1008
        diag2 = await _query_control(hub, {"op": "diagnostics"})
        assert diag2["value"]["rejected_creates"] == 2
        assert diag2["value"]["offline_reason"] == "invalid_session_create"

        # Valid owner session connects then closes cleanly
        nonce = "b" * 32
        proof = owner_proof("a" * 32, OWNER_APP_ROLE, nonce)
        ws_ok = _FakeWS(
            [
                json.dumps(
                    {
                        "type": "session.create",
                        "data": {"mode": "dry-run", "modes": ["dry-run"], "owner_nonce": nonce, "owner_proof": proof},
                    }
                )
            ],
            close_code=1000,
        )
        await hub.websocket(ws_ok)
        diag3 = await _query_control(hub, {"op": "diagnostics"})
        assert diag3["value"]["ever_connected"] is True
        assert diag3["value"]["disconnects"] == 1
        assert diag3["value"]["offline_reason"] == "closed:1000"
        assert await _query_control(hub, {"op": "tasks"}) == {"offline": True}

    asyncio.run(_run())


@pytest.mark.skipif(sys.platform != "win32", reason="Windows loopback control test")
def test_windows_control_diagnostics_requires_token(tmp_path):
    async def _run():
        hub = Hub(Config())
        path = tmp_path / "control-8765.json"
        async with await _start_windows_control(hub, path):
            endpoint = json.loads(path.read_text(encoding="utf-8"))
            reader, writer = await asyncio.open_connection("127.0.0.1", endpoint["port"])
            writer.write(json.dumps({"op": "diagnostics"}).encode() + b"\n")
            await writer.drain()
            unauth = json.loads((await reader.readline()).decode())
            writer.close()
            assert unauth == {"error": "unauthorized"}

            reader, writer = await asyncio.open_connection("127.0.0.1", endpoint["port"])
            writer.write(json.dumps({"op": "diagnostics", "token": endpoint["token"]}).encode() + b"\n")
            await writer.drain()
            auth = json.loads((await reader.readline()).decode())
            writer.close()
            assert auth["value"]["offline_reason"] == "awaiting_connection"

    asyncio.run(_run())
