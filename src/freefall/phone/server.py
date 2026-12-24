"""HTTPS phone page and websocket on the local network.

The Mac app's brain stays on loopback. This second listener serves a page
the phone can open, after a pairing code. A paired phone can type or speak;
the enrolled voiceprint is shown in the debug log.
"""

from __future__ import annotations

import asyncio
import base64
import hmac
import ipaddress
import json
import re
import secrets
from pathlib import Path

from starlette.applications import Starlette
from starlette.requests import Request
from starlette.responses import HTMLResponse, JSONResponse, Response
from starlette.routing import Route, WebSocketRoute
from starlette.websockets import WebSocket, WebSocketDisconnect

from ..audio.speaker import SpeakerBook
from ..audio.stt import make_stt, voice_stays_local
from ..audio.utterance import clean_transcript, heard_speech
from ..live.agent import voiced
from ..speech_guard import MIN_VOICE_S, PlaybackGate, clean_reply
from .certs import ensure_cert, lan_addresses
from .intent import strip_wake

PHONE_PORT = 8766
STATIC = Path(__file__).with_name("static") / "index.html"


def local_model_list(cfg) -> dict:
    """Models that are actually on this Mac right now."""
    from ..local_models import inventory

    return inventory(cfg)
RATE = 24_000
SILENCE_S = 0.95
MAX_UTTER_S = 20


def phone_dir() -> Path:
    folder = Path.home() / ".freefall" / "phone"
    folder.mkdir(parents=True, exist_ok=True)
    try:
        folder.chmod(0o700)
    except OSError:
        pass
    return folder


def _saved_pin() -> str:
    path = phone_dir() / "pin"
    try:
        pin = path.read_text().strip()
        if len(pin) == 6 and pin.isdigit():
            return pin
    except OSError:
        pass
    try:
        pin = str(json.loads(phone_status_path().read_text()).get("pin") or "")
        if len(pin) == 6 and pin.isdigit():
            path.write_text(pin)
            path.chmod(0o600)
            return pin
    except (OSError, ValueError, TypeError):
        pass
    pin = f"{secrets.randbelow(1_000_000):06d}"
    path.write_text(pin)
    try:
        path.chmod(0o600)
    except OSError:
        pass
    return pin


def _saved_tokens() -> set[str]:
    path = phone_dir() / "tokens.json"
    try:
        data = json.loads(path.read_text())
        return {str(t) for t in data if t}
    except (OSError, ValueError, TypeError):
        return set()


def _write_tokens(tokens: set[str]) -> None:
    path = phone_dir() / "tokens.json"
    path.write_text(json.dumps(sorted(tokens)))
    try:
        path.chmod(0o600)
    except OSError:
        pass


def phone_status_path() -> Path:
    return Path.home() / ".freefall" / "phone.json"


def _private_client(host: str | None) -> bool:
    if not host:
        return False
    if host.startswith("::ffff:"):
        host = host[7:]
    try:
        addr = ipaddress.ip_address(host)
    except ValueError:
        return host in {"localhost"}
    return addr.is_private or addr.is_loopback or addr.is_link_local


def _allowed_client(host: str | None) -> bool:
    # Starlette's TestClient uses this name; a real phone never does.
    return host == "testclient" or _private_client(host)


class PhoneServer:
    def __init__(self, hub, *, port: int = PHONE_PORT, tls: bool = True, host: str = "0.0.0.0"):
        self.hub = hub
        self.port = port
        self.tls = tls
        self.host = host
        self.pin = _saved_pin()
        self.tokens: set[str] = _saved_tokens()
        from ..audio.speaker import ensure_cam_model

        ensure_cam_model()
        self.book = SpeakerBook(phone_dir() / "voice.json")
        self._server = None
        self._task: asyncio.Task | None = None
        self._public: asyncio.AbstractServer | None = None
        self._internal_port: int | None = None

    def owner_session(self):
        owned = [s for s in self.hub.sessions if getattr(s, "owner", False)]
        if owned:
            return owned[0]
        if self.hub.sessions and not self.hub.owner_only:
            return next(iter(self.hub.sessions))
        return None

    def status(self) -> dict:
        urls = []
        scheme = "https" if self.tls else "http"
        for ip in lan_addresses() or ["127.0.0.1"]:
            urls.append(f"{scheme}://{ip}:{self.port}")
        return {
            "url": urls[0],
            "urls": urls,
            "pin": self.pin,
            "enrolled": self.book.enrolled,
            "port": self.port,
            "models": local_model_list(self.hub.cfg),
        }

    def write_status(self) -> None:
        path = phone_status_path()
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(self.status()))
        try:
            path.chmod(0o600)
        except OSError:
            pass

    def app(self) -> Starlette:
        server = self

        async def guard(request: Request):
            host = request.client.host if request.client else ""
            if not _allowed_client(host):
                return JSONResponse({"error": "local network only"}, status_code=403)
            return None

        async def index(request: Request):
            blocked = await guard(request)
            if blocked:
                return blocked
            return HTMLResponse(STATIC.read_text())

        async def status(request: Request):
            blocked = await guard(request)
            if blocked:
                return blocked
            token = request.query_params.get("token", "")
            if token not in server.tokens:
                return JSONResponse({"error": "pair first"}, status_code=401)
            return JSONResponse({"enrolled": server.book.enrolled, "ok": True, "models": local_model_list(server.hub.cfg)})

        async def pair(request: Request):
            blocked = await guard(request)
            if blocked:
                return blocked
            try:
                body = await request.json()
            except Exception:
                return JSONResponse({"error": "invalid pair request"}, status_code=400)
            pin = str(body.get("pin") or "")
            if not hmac.compare_digest(pin, server.pin):
                return JSONResponse({"error": "wrong code"}, status_code=403)
            token = secrets.token_hex(24)
            server.tokens.add(token)
            _write_tokens(server.tokens)
            return JSONResponse({"token": token, "enrolled": server.book.enrolled})

        async def cert(_request: Request):
            cert_path = phone_dir() / "cert.pem"
            if not cert_path.exists():
                return Response("no certificate", status_code=404)
            return Response(cert_path.read_bytes(), media_type="application/x-pem-file")

        async def ws_endpoint(ws: WebSocket):
            host = ws.client.host if ws.client else ""
            if not _allowed_client(host):
                await ws.close(code=1008)
                return
            await ws.accept()
            await PhoneClient(server, ws).run()

        return Starlette(
            routes=[
                Route("/", index),
                Route("/status", status),
                Route("/pair", pair, methods=["POST"]),
                Route("/cert.pem", cert),
                WebSocketRoute("/ws", ws_endpoint),
            ]
        )

    async def start(self) -> None:
        import socket
        import uvicorn

        ssl_cert = ssl_key = None
        bind_host, bind_port = self.host, self.port
        if self.tls:
            cert, key = ensure_cert(phone_dir())
            ssl_cert, ssl_key = str(cert), str(key)
            # Phones often open http://ip:8766. Keep HTTPS on a loopback port
            # and let 8766 accept both HTTP (redirect) and TLS.
            sock = socket.socket()
            sock.bind(("127.0.0.1", 0))
            bind_port = sock.getsockname()[1]
            sock.close()
            bind_host = "127.0.0.1"
            self._internal_port = bind_port
        config = uvicorn.Config(
            self.app(),
            host=bind_host,
            port=bind_port,
            log_level="warning",
            ssl_certfile=ssl_cert,
            ssl_keyfile=ssl_key,
            lifespan="off",
        )
        self._server = uvicorn.Server(config)
        self.write_status()
        self._task = asyncio.create_task(self._server.serve())
        asyncio.create_task(self._refresh_models())
        # Give the listener a moment so a failed bind surfaces here.
        for _ in range(50):
            if self._server.started:
                break
            if self._task.done():
                await self._task
            await asyncio.sleep(0.05)
        if self.tls:
            self._public = await asyncio.start_server(self._accept_public, self.host, self.port)
        scheme = "https" if self.tls else "http"
        print(f"phone page on {scheme}://{self.status()['url'].split('://', 1)[-1]}  code {self.pin}", flush=True)
        spec = getattr(self.hub.cfg, "stt", "")
        if spec:
            try:
                from ..audio.local_speech import is_local, preload

                if is_local(spec):
                    preload(spec)
            except Exception:
                pass

    async def _accept_public(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        try:
            async with asyncio.timeout(8):
                first = await reader.read(1)
            if not first:
                return
            if first[0] == 0x16:
                await self._forward_tls(first, reader, writer)
                return
            await self._http_redirect(first, reader, writer)
        except Exception:
            pass
        finally:
            try:
                writer.close()
                await writer.wait_closed()
            except Exception:
                pass

    async def _forward_tls(self, first: bytes, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        if self._internal_port is None:
            return
        back_r, back_w = await asyncio.open_connection("127.0.0.1", self._internal_port)
        back_w.write(first)
        await back_w.drain()

        async def pipe(src: asyncio.StreamReader, dst: asyncio.StreamWriter) -> None:
            try:
                while True:
                    data = await src.read(65536)
                    if not data:
                        break
                    dst.write(data)
                    await dst.drain()
            except Exception:
                pass
            finally:
                try:
                    dst.close()
                except Exception:
                    pass

        await asyncio.gather(pipe(reader, back_w), pipe(back_r, writer), return_exceptions=True)

    async def _http_redirect(self, first: bytes, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        buf = first
        while b"\r\n\r\n" not in buf and len(buf) < 65536:
            async with asyncio.timeout(5):
                chunk = await reader.read(4096)
            if not chunk:
                break
            buf += chunk
        path = "/"
        host = ""
        try:
            head = buf.split(b"\r\n\r\n", 1)[0].decode("latin1", "replace")
            lines = head.split("\r\n")
            parts = lines[0].split()
            if len(parts) >= 2 and parts[1].startswith("/"):
                path = parts[1]
            for line in lines[1:]:
                if line.lower().startswith("host:"):
                    host = line.split(":", 1)[1].strip()
                    break
        except Exception:
            pass
        if path.startswith("/cert.pem"):
            cert_path = phone_dir() / "cert.pem"
            body = cert_path.read_bytes() if cert_path.exists() else b"no certificate"
            writer.write(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/x-pem-file\r\n"
                + f"Content-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode()
                + body
            )
            await writer.drain()
            return
        hostname = host.split(":")[0] if host else (lan_addresses() or ["127.0.0.1"])[0]
        target = f"https://{hostname}:{self.port}{path}"
        page = (
            "<!DOCTYPE html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>"
            "<title>Freefall phone</title>"
            "<body style='font:18px -apple-system;padding:1.4rem;background:#11140f;color:#f3f0e6'>"
            "<h1>Freefall</h1>"
            "<p>The phone microphone needs the secure page.</p>"
            f"<p><a style='color:#c8f06a' href='{target}'>Open {target}</a></p>"
            "<p>If the browser warns about the certificate, tap Show Details or Advanced, then continue.</p>"
            f"<p><a style='color:#c8f06a' href='http://{hostname}:{self.port}/cert.pem'>Download the Freefall certificate</a></p>"
            "</body>"
        ).encode()
        writer.write(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n"
            + f"Content-Length: {len(page)}\r\nConnection: close\r\n\r\n".encode()
            + page
        )
        await writer.drain()

    async def _refresh_models(self) -> None:
        # The first probe can miss a local server that is still waking up.
        await asyncio.sleep(1.5)
        try:
            self.write_status()
        except Exception:
            pass

    async def stop(self) -> None:
        if self._public is not None:
            self._public.close()
            await self._public.wait_closed()
            self._public = None
        if self._server is not None:
            self._server.should_exit = True
        if self._task is not None:
            try:
                async with asyncio.timeout(3):
                    await self._task
            except (TimeoutError, asyncio.CancelledError):
                self._task.cancel()
        try:
            phone_status_path().unlink()
        except OSError:
            pass


class PhoneClient:
    def __init__(self, server: PhoneServer, ws: WebSocket):
        self.server = server
        self.ws = ws
        self.authed = False
        self.listening = False
        self.call = False
        self.hold = False
        self.buf = bytearray()
        self.speaking = False
        self.quiet = 0.0
        self.voiced_s = 0.0
        self.preroll = bytearray()
        self.busy = False
        self.packets = 0
        self.last_level_t = 0.0
        self.gate = PlaybackGate()

    async def send(self, **data) -> None:
        await self.ws.send_json(data)

    async def debug(self, step: str, detail: str = "") -> None:
        await self.send(type="debug", step=step, detail=detail)

    async def run(self) -> None:
        try:
            while True:
                msg = await self.ws.receive()
                if msg["type"] == "websocket.disconnect":
                    return
                if "text" in msg and msg["text"] is not None:
                    await self.on_text(msg["text"])
                elif "bytes" in msg and msg["bytes"] is not None:
                    await self.on_audio(msg["bytes"])
        except WebSocketDisconnect:
            return

    async def on_text(self, raw: str) -> None:
        try:
            data = json.loads(raw)
        except ValueError:
            await self.send(type="error", reason="invalid message")
            return
        kind = data.get("type")
        if kind == "hello":
            token = str(data.get("token") or "")
            if token not in self.server.tokens:
                await self.send(type="error", reason="pair this phone first")
                await self.ws.close(code=1008)
                return
            self.authed = True
            await self.send(type="ready", enrolled=self.server.book.enrolled)
            await self.debug("paired", "phone connected")
            asyncio.create_task(self.warm_speech())
            return
        if not self.authed:
            await self.send(type="error", reason="pair this phone first")
            return
        if kind == "listen":
            was = self.listening
            self.listening = bool(data.get("on"))
            self.call = bool(data.get("call")) and self.listening
            self.hold = bool(data.get("hold")) and self.listening
            await self.debug("mic", "listening" if self.listening else "stopped")
            if self.listening:
                self.buf.clear()
                self.speaking = False
                self.quiet = 0.0
                self.voiced_s = 0.0
                self.preroll.clear()
            elif was and not self.hold:
                await self.flush_utterance()
            return
        if kind == "utterance_end":
            await self.flush_utterance()
            return
        if kind == "text":
            text = str(data.get("text") or "").strip()
            if text:
                await self.run_text(text)
            return
        if kind == "enroll":
            await self.enroll(data)
            return
        if kind == "forget":
            self.server.book.forget()
            self.server.write_status()
            await self.send(type="ready", enrolled=False)
            return

    async def enroll(self, data: dict) -> None:
        rate = int(data.get("rate") or RATE)
        clips = []
        for item in data.get("clips") or []:
            try:
                clips.append((base64.b64decode(item), rate))
            except Exception:
                await self.send(type="error", reason="could not read an enrollment clip")
                return
        if not self.server.book.enroll(clips):
            await self.send(type="error", reason="those clips did not sound like one clear voice; try again")
            return
        self.server.write_status()
        await self.send(type="enrolled")

    async def on_audio(self, pcm: bytes) -> None:
        if not self.authed or not self.listening or not pcm:
            return
        if len(pcm) % 2:
            return
        if self.gate.blocked() or self.busy:
            return
        dur = len(pcm) / 2 / RATE
        self.packets += 1
        if self.hold:
            # Hold to talk keeps the whole press, including the quiet lead-in.
            self.buf.extend(pcm)
            if voiced(pcm, threshold=0.004):
                self.speaking = True
                self.quiet = 0.0
        else:
            loud = voiced(pcm, threshold=0.004)
            preroll_max = int(RATE * 2 * 0.35)
            if loud:
                self.voiced_s += dur
                if not self.speaking and self.voiced_s < MIN_VOICE_S:
                    self.preroll.extend(pcm)
                    if len(self.preroll) > preroll_max:
                        del self.preroll[: len(self.preroll) - preroll_max]
                else:
                    if not self.speaking:
                        self.speaking = True
                        self.buf.extend(self.preroll)
                        self.preroll.clear()
                    self.quiet = 0.0
                    self.buf.extend(pcm)
            else:
                self.voiced_s = 0.0
                self.preroll.extend(pcm)
                if len(self.preroll) > preroll_max:
                    del self.preroll[: len(self.preroll) - preroll_max]
                if self.speaking:
                    self.buf.extend(pcm)
                    self.quiet += dur
        now = asyncio.get_running_loop().time()
        if now - self.last_level_t >= 0.8:
            self.last_level_t = now
            await self.debug("level", f"{_rms(pcm):.4f}  packets {self.packets}")
        # Hold to talk keeps the whole press. Hands free ends after a pause.
        if (not self.hold) and self.speaking and self.quiet >= SILENCE_S:
            await self.flush_utterance()
            return
        if len(self.buf) > RATE * 2 * MAX_UTTER_S:
            await self.flush_utterance()

    async def flush_utterance(self) -> None:
        if len(self.buf) < RATE // 2:  # under 0.25 s is a tap, not speech
            self.buf.clear()
            self.speaking = False
            self.quiet = 0.0
            self.voiced_s = 0.0
            self.preroll.clear()
            return
        utterance = bytes(self.buf)
        self.buf.clear()
        self.speaking = False
        self.quiet = 0.0
        self.voiced_s = 0.0
        self.preroll.clear()
        asyncio.create_task(self.handle(utterance))

    async def ensure_live(self) -> None:
        session = self.server.owner_session()
        if session is None:
            await self.debug("mac", "Freefall app is not connected")
            await self.send(type="error", reason="Open Freefall on the Mac and wait until it is connected.")
            return
        if session.live is None:
            spec = "local:" if voice_stays_local(session.cfg) else (session.cfg.live_provider or "local:")
            try:
                await session.live_start(spec, speak=False)
            except Exception as exc:
                await self.send(type="error", reason=f"Live did not start: {exc}")

    async def handle(self, pcm: bytes) -> None:
        if self.busy:
            await self.send(type="reject", reason="Still working on the last request.")
            await self.debug("busy", "waiting for the last request")
            return
        self.busy = True
        try:
            secs = len(pcm) / 2 / RATE
            await self.debug("audio", f"{secs:.1f}s captured")
            if not heard_speech(pcm, RATE) and _rms(pcm) < 0.002:
                await self.debug("vad", "too quiet, ignored")
                return
            session = self.server.owner_session()
            if session is None:
                await self.send(type="error", reason="Open Freefall on the Mac and wait until it is connected.")
                return
            await self.debug("stt", "transcribing")
            try:
                text = clean_transcript(await make_stt(session.cfg.stt, session.cfg).transcribe(pcm, RATE) or "")
            except Exception as exc:
                await self.debug("stt", f"failed: {exc}")
                await self.send(type="error", reason=f"speech-to-text failed: {exc}")
                return
            if not text:
                await self.debug("stt", "no words")
                await self.send(type="reject", reason="No words heard.")
                return
            if self.gate.ignore_transcript(text):
                await self.debug("echo", "ignored own reply or courtesy")
                return
            await self.send(type="heard", text=text, score=0)
            command = strip_wake(text) or text
            await self.debug("run", command)
            session = self.server.owner_session() or session
            await self.run_command(session, pcm, command)
            asyncio.create_task(self.note_speaker(pcm))
            await self.debug("done", command)
        except WebSocketDisconnect:
            raise
        except Exception as exc:
            try:
                await self.debug("error", str(exc))
                await self.send(type="error", reason=f"command failed: {exc}")
            except Exception:
                pass
        finally:
            self.busy = False

    async def run_text(self, text: str) -> None:
        if self.busy:
            await self.send(type="reject", reason="Still working on the last request.")
            return
        self.busy = True
        try:
            await self.debug("typed", text)
            session = self.server.owner_session()
            if session is None:
                await self.send(type="error", reason="Open Freefall on the Mac and wait until it is connected.")
                return
            await self.send(type="heard", text=text, score=1)
            session = self.server.owner_session() or session
            command = strip_wake(text) or text
            if self.gate.ignore_transcript(command):
                await self.debug("echo", "ignored own reply or courtesy")
                return
            await self.run_command(session, b"", command)
            await self.debug("done", text)
        except WebSocketDisconnect:
            raise
        except Exception as exc:
            try:
                await self.debug("error", str(exc))
                await self.send(type="error", reason=f"command failed: {exc}")
            except Exception:
                pass
        finally:
            self.busy = False

    async def run_command(self, session, pcm: bytes, text: str) -> None:
        from ..instant import match

        # Instant commands skip the planner, so a call can answer quickly.
        from ..quick import answer as quick_answer
        from ..quick import match as quick_match

        if (job := quick_match(text)) and hasattr(session, "start"):
            await session.start(text, user=True)
            running = getattr(session, "job", None)
            if running is not None:
                try:
                    await running
                except Exception:
                    pass
            spoken = (getattr(session, "last_say", "") or "").strip() or (await quick_answer(job))
            await self.speak_out((spoken or _line(session, f"Done. {text}", f"ہو گیا۔ {text}", text))[:240])
            return
        intent = match(text)
        ring = getattr(session, "ring", None)
        no_frame = ring is not None and hasattr(ring, "newest") and ring.newest() is None
        if intent is not None and intent.kind == "open" and no_frame:
            from ..instant import plan

            lines = plan(intent, 8, 8)
            if session.live is not None:
                await session.live_act(lines)
            else:
                await session.brain().raw(lines)
            await self.speak_out(_line(session, f"Done. {text}", f"ہو گیا۔ {text}", text))
            return
        if intent is not None:
            await session.listen(pcm, transcript=text)
            job = getattr(session, "job", None)
            if job is not None:
                try:
                    await job
                except Exception:
                    pass
            await self.speak_out(_line(session, f"Done. {text}", f"ہو گیا۔ {text}", text))
            return
        if not _needs_screen(text):
            reply = await self.reply_text(session, text)
            await self.speak_out(reply or _line(session, "Done.", "ہو گیا۔", text))
            return
        await self.ensure_live()
        session = self.server.owner_session() or session
        live = session.live
        if live is not None:
            live.agent_text = ""
            live.last_reply = ""
            started = int(getattr(live, "turns_done", 0) or 0)
            await live.backend.send_text(text)
            reply = ""
            idle = 0
            dropped = False
            current = live
            for _ in range(300):
                # Keep the agent we started. session.live can become None if
                # the Mac app reconnects or Live stops mid-command.
                current = session.live if session.live is not None else live
                if session.live is None:
                    dropped = True
                reply = (
                    (getattr(current, "last_reply", "") or "")
                    or (getattr(current, "agent_text", "") or "")
                ).strip()
                busy = getattr(getattr(current, "backend", None), "_busy", False)
                tools = getattr(current, "_tool_tasks", {}) or {}
                running = any(not task.done() for task in tools.values())
                finished = int(getattr(current, "turns_done", 0) or 0) > started
                if dropped and not busy:
                    break
                if finished and not busy and not running:
                    idle += 1
                    if idle >= 2:
                        break
                else:
                    idle = 0
                await asyncio.sleep(0.1)
            if not reply and dropped:
                reply = _line(session, "The Mac session dropped before that finished.", "میک کا سیشن بیچ میں بند ہو گیا۔", text)
            act_error = _last_act_error(current, session)
            if act_error:
                reply = act_error
            await self.speak_out((reply or _line(session, "Done.", "ہو گیا۔", text))[:300])
            return
        await session.listen(pcm, transcript=text)
        job = getattr(session, "job", None)
        if job is not None:
            try:
                await job
            except Exception:
                pass
        await self.speak_out(_latest_reply(session) or _line(session, "Done.", "ہو گیا۔", text))

    async def warm_speech(self) -> None:
        session = self.server.owner_session()
        spec = getattr(getattr(session, "cfg", None), "stt", "") if session is not None else ""
        if not spec:
            return
        try:
            stt = make_stt(spec, session.cfg)
            warm = getattr(stt, "warm", None)
            if warm is not None:
                await warm()
            await self.debug("stt", "ready")
        except Exception as exc:
            await self.debug("stt", f"warm failed: {exc}")

    async def note_speaker(self, pcm: bytes) -> None:
        if not self.server.book.enrolled:
            await self.debug("speaker", "no voiceprint yet")
            return
        try:
            ok, score = await asyncio.to_thread(self.server.book.matches, pcm, RATE)
            await self.debug("speaker", f"score {score:.3f} {'match' if ok else 'different mic or voice, still running because this phone is paired'}")
        except Exception as exc:
            await self.debug("speaker", str(exc))

    async def reply_text(self, session, text: str) -> str:
        from ..providers import get_provider
        from ..providers.base import Message

        lang = getattr(getattr(session, "cfg", None), "stt_language", "")
        system = (
            "You are Freefall on a phone call. Answer in one or two short spoken sentences. "
            "Do not use markdown. Never say thanks, thank you, welcome, or you're welcome. "
            "Do the request. Do not greet."
        )
        if str(lang).startswith("ur"):
            system += " Answer in Urdu."
        planner = get_provider(session.cfg.provider, session.cfg)
        chunks: list[str] = []
        async for delta in planner.stream(
            [Message("system", system), Message("user", text)],
            images=(),
            max_tokens=120,
        ):
            chunks.append(str(delta))
        return "".join(chunks).strip()

    async def speak_out(self, text: str) -> None:
        from ..audio.tts import speak_pcm_async

        line = clean_reply(text)
        if not line or self.gate.ignore_transcript(line):
            return
        await self.debug("reply", line[:300])
        await self.send(type="reply", text=line[:300])
        try:
            pcm = await speak_pcm_async(line[:300])
        except Exception:
            pcm = b""
        self.gate.hold(line, pcm, 24000)
        if pcm:
            await self.ws.send_bytes(pcm)


_NO_SCREEN = (
    "Freefall cannot see the screen. Turn on Screen Recording for Freefall, "
    "then quit and reopen it."
)


def _line(session, english: str, urdu: str, heard: str = "") -> str:
    from ..audio.tts import wants_urdu

    lang = getattr(getattr(session, "cfg", None), "stt_language", "")
    return urdu if wants_urdu(lang, heard) else english


def _screen_problem(session) -> str:
    ring = getattr(session, "ring", None)
    if ring is None or not hasattr(ring, "newest"):
        return ""
    if ring.newest() is None:
        return _line(
            session,
            _NO_SCREEN,
            "فری فال اسکرین نہیں دیکھ سکتا۔ اسکرین ریکارڈنگ آن کرو، پھر فری فال بند کر کے دوبارہ کھولو۔",
        )
    return ""


def _last_act_error(live, session=None) -> str:
    for item in reversed(getattr(live, "trace", []) or []):
        if item.get("tool") != "act":
            continue
        result = item.get("result") or {}
        err = str(result.get("error") or "")
        done = " ".join(str(x) for x in (result.get("done") or []))
        blob = f"{err} {done}".lower()
        if result.get("ok") is False or "need a frame" in blob or "no screen" in blob:
            if "frame" in blob or "screen" in blob:
                return _line(
                    session,
                    _NO_SCREEN,
                    "فری فال اسکرین نہیں دیکھ سکتا۔ اسکرین ریکارڈنگ آن کرو، پھر فری فال بند کر کے دوبارہ کھولو۔",
                )
            return (err or done or "that did not run")[:300]
        return ""
    return ""


_SCREEN = re.compile(
    r"\b(screen|click|scroll|open|close|type|press|window|tab|safari|chrome|finder|button|desktop|look|see|screenshot|what's on|whats on)\b",
    re.I,
)


def _needs_screen(text: str) -> bool:
    return bool(_SCREEN.search(text or ""))


def _rms(pcm: bytes) -> float:
    import array
    import math

    a = array.array("h")
    a.frombytes(pcm[: len(pcm) // 2 * 2])
    if not a:
        return 0.0
    return math.sqrt(sum(x * x for x in a) / len(a)) / 32768


def _latest_reply(session) -> str:
    for attr in ("last_say", "answer", "last_answer"):
        value = getattr(session, attr, None)
        if isinstance(value, str) and value.strip():
            return value.strip()
    return ""


async def start_phone(hub, port: int = PHONE_PORT, tls: bool = True, host: str = "0.0.0.0") -> PhoneServer:
    server = PhoneServer(hub, port=port, tls=tls, host=host)
    await server.start()
    return server
