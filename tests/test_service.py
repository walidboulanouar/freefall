"""The Freefall LaunchAgent config stays local and never stores the owner token."""

from pathlib import Path

from freefall import service


def test_default_config_keeps_voice_and_phone_on_this_mac():
    cfg = service.default_config()
    assert cfg["provider"].startswith("ollama:")
    assert cfg["stt"] == "whisper:turbo"
    assert cfg["phone"] is True
    assert "--phone" in cfg["arguments"]
    assert "--stt-language" in cfg["arguments"]
    assert "en" in cfg["arguments"]


def test_plist_runs_the_service_and_keeps_it_alive(tmp_path, monkeypatch):
    monkeypatch.setattr(service, "home", lambda: tmp_path)
    monkeypatch.setattr(service, "python_bin", lambda: "/usr/bin/python3")
    monkeypatch.setattr(service, "install_record", lambda: {"root": "/tmp/freefall", "python": "/usr/bin/python3"})
    body = service.plist_body("/usr/bin/python3")
    assert "ai.freefall.brain" in body
    assert "<string>service</string>" in body
    assert "<string>run</string>" in body
    assert "<key>KeepAlive</key>" in body
    assert "FREEFALL_OWNER_TOKEN" not in body
    assert "ghp_" not in body


def test_install_restarts_when_the_running_language_is_stale(tmp_path, monkeypatch):
    monkeypatch.setattr(service, "home", lambda: tmp_path)
    saved = service.default_config()
    saved["arguments"] = ["--stt", "whisper:turbo", "--stt-language", "en", "--phone"]
    service.write_config(saved)
    stale = dict(saved)
    stale["arguments"] = ["--stt", "whisper:turbo", "--stt-language", "ur", "--phone"]
    service.write_running(stale)
    assert service.running_matches(service.read_config()) is False
    service.write_running(saved)
    assert service.running_matches(service.read_config()) is True


def test_write_config_is_owner_only(tmp_path, monkeypatch):
    monkeypatch.setattr(service, "home", lambda: tmp_path)
    path = service.write_config(service.default_config())
    assert path.exists()
    assert oct(path.stat().st_mode)[-3:] == "600"
    assert "token" not in path.read_text()
