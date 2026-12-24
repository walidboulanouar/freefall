"""A user LaunchAgent that keeps the Freefall brain running.

The Mac app uses this service for the brain, local models, speech, the phone
page, and Mac control. The service stays up after the app quits. The owner
token lives in the login Keychain, never in the plist or a log.
"""

from __future__ import annotations

import json
import os
import secrets
import subprocess
import sys
from pathlib import Path

LABEL = "ai.freefall.brain"
KEYCHAIN_SERVICE = "ai.freefall.service"
KEYCHAIN_ACCOUNT = "owner"


def home() -> Path:
    return Path.home()


def support_dir() -> Path:
    return home() / "Library/Application Support/Freefall"


def config_path() -> Path:
    return support_dir() / "service.json"


def running_path() -> Path:
    return support_dir() / "service.running.json"


def write_running(cfg: dict) -> None:
    support_dir().mkdir(parents=True, exist_ok=True)
    running_path().write_text(json.dumps(cfg, indent=2) + "\n")


def running_matches(cfg: dict) -> bool:
    try:
        return json.loads(running_path().read_text()) == cfg
    except (OSError, ValueError):
        return False


def plist_path() -> Path:
    return home() / "Library/LaunchAgents" / f"{LABEL}.plist"


def log_path() -> Path:
    folder = home() / "Library/Logs/Freefall"
    folder.mkdir(parents=True, exist_ok=True)
    return folder / "service.log"


def install_record() -> dict:
    path = support_dir() / "brain.json"
    try:
        return json.loads(path.read_text())
    except (OSError, ValueError):
        return {}


def python_bin() -> str:
    rec = install_record()
    python = rec.get("python")
    if python and Path(python).exists():
        return python
    return sys.executable


def default_config() -> dict:
    return {
        "host": "127.0.0.1",
        "port": 8765,
        "provider": "ollama:qwen3-vl:4b-instruct",
        "stt": "whisper:turbo",
        "phone": True,
        "phone_port": 8766,
        "arguments": ["--stt", "whisper:turbo", "--stt-language", "en", "--phone"],
    }


def read_config() -> dict:
    cfg = default_config()
    try:
        saved = json.loads(config_path().read_text())
    except (OSError, ValueError):
        saved = {}
    if isinstance(saved, dict):
        cfg.update({k: saved[k] for k in saved if k in cfg or k == "arguments"})
    return cfg


def write_config(cfg: dict) -> Path:
    support_dir().mkdir(parents=True, exist_ok=True)
    path = config_path()
    path.write_text(json.dumps(cfg, indent=2) + "\n")
    try:
        path.chmod(0o600)
    except OSError:
        pass
    return path


def _security(args: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(["/usr/bin/security", *args], capture_output=True, text=True, timeout=8)


def read_owner_token() -> str | None:
    r = _security(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT, "-w"])
    token = (r.stdout or "").strip()
    return token if r.returncode == 0 and len(token) >= 32 else None


def write_owner_token(token: str) -> None:
    _security(["delete-generic-password", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT])
    r = _security(["add-generic-password", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT, "-w", token])
    if r.returncode != 0:
        raise RuntimeError("could not save the Freefall service token in the Keychain")


def ensure_owner_token() -> str:
    token = read_owner_token()
    if token:
        return token
    token = secrets.token_hex(32)
    write_owner_token(token)
    return token


def plist_body(python: str | None = None) -> str:
    python = python or python_bin()
    log = str(log_path())
    root = install_record().get("root") or str(Path(__file__).resolve().parents[2])
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{python}</string>
    <string>-m</string>
    <string>freefall.cli</string>
    <string>service</string>
    <string>run</string>
  </array>
  <key>WorkingDirectory</key>
  <string>{root}</string>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>StandardOutPath</key>
  <string>{log}</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"""


def write_plist() -> Path:
    path = plist_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(plist_body())
    return path


def _uid() -> str:
    return str(os.getuid())


def _launchctl(args: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(["/bin/launchctl", *args], capture_output=True, text=True, timeout=15)


def loaded() -> bool:
    r = _launchctl(["print", f"gui/{_uid()}/{LABEL}"])
    return r.returncode == 0


def _wait_until_up(timeout: float = 25) -> dict:
    import time

    deadline = time.time() + timeout
    last = status()
    while time.time() < deadline:
        last = status()
        if last["brain"] and (not read_config().get("phone") or last["phone"]):
            return last
        time.sleep(0.25)
    return last


def install(cfg: dict | None = None) -> dict:
    before = read_config() if config_path().exists() else None
    if cfg:
        write_config(cfg)
    elif not config_path().exists():
        write_config(default_config())
    ensure_owner_token()
    write_plist()
    domain = f"gui/{_uid()}"
    current = status()
    cfg_now = read_config()
    # The app writes service.json before calling install. Comparing the file
    # to itself would skip the restart and leave the old language running.
    same = before == cfg_now and running_matches(cfg_now)
    if current["loaded"] and current["brain"] and same and (not cfg_now.get("phone") or current["phone"]):
        return current
    if loaded():
        _launchctl(["bootout", f"{domain}/{LABEL}"])
        time_mod = __import__("time")
        time_mod.sleep(0.3)
    r = _launchctl(["bootstrap", domain, str(plist_path())])
    if r.returncode != 0 and "already" not in (r.stderr or "").lower():
        # Older macOS: load still works when bootstrap is unavailable.
        r = _launchctl(["load", "-w", str(plist_path())])
    _launchctl(["enable", f"{domain}/{LABEL}"])
    _launchctl(["kickstart", "-k", f"{domain}/{LABEL}"])
    return _wait_until_up()


def stop() -> dict:
    domain = f"gui/{_uid()}"
    if loaded():
        _launchctl(["bootout", f"{domain}/{LABEL}"])
    else:
        _launchctl(["unload", str(plist_path())])
    return status()


def uninstall() -> dict:
    stop()
    try:
        plist_path().unlink()
    except OSError:
        pass
    return status()


def _listening(host: str, port: int) -> bool:
    import socket

    try:
        with socket.create_connection((host, port), 0.4):
            return True
    except OSError:
        return False


def status() -> dict:
    cfg = read_config()
    host = str(cfg.get("host") or "127.0.0.1")
    port = int(cfg.get("port") or 8765)
    phone_port = int(cfg.get("phone_port") or 8766)
    return {
        "label": LABEL,
        "installed": plist_path().exists(),
        "loaded": loaded(),
        "brain": _listening(host, port),
        "phone": _listening("127.0.0.1", phone_port) if cfg.get("phone") else False,
        "provider": cfg.get("provider"),
        "stt": cfg.get("stt"),
        "port": port,
        "phone_port": phone_port,
        "config": str(config_path()),
        "plist": str(plist_path()),
        "log": str(log_path()),
    }


def run() -> int:
    """LaunchAgent entry: start the brain with the saved service config."""
    from .cli import main

    cfg = read_config()
    write_running(cfg)
    token = ensure_owner_token()
    os.environ["FREEFALL_OWNER_TOKEN"] = token
    os.environ["FREEFALL_APP_KEYS"] = os.environ.get("FREEFALL_APP_KEYS", "")
    os.environ.pop("FREEFALL_EXIT_WITH_APP", None)
    argv = [
        "serve",
        "--host",
        str(cfg.get("host") or "127.0.0.1"),
        "--port",
        str(int(cfg.get("port") or 8765)),
        "--app-provider",
        str(cfg.get("provider") or default_config()["provider"]),
    ]
    extra = cfg.get("arguments") or []
    if isinstance(extra, list):
        argv.extend(str(x) for x in extra)
    elif cfg.get("stt"):
        argv.extend(["--stt", str(cfg["stt"])])
        if cfg.get("phone"):
            argv.append("--phone")
    if cfg.get("phone") and "--phone" not in argv:
        argv.append("--phone")
    if cfg.get("phone_port"):
        argv.extend(["--phone-port", str(int(cfg["phone_port"]))])
    return main(argv)
