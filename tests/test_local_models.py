"""Local model inventory: running servers, installed speech, human-like pick."""

from freefall.config import Config
from freefall.local_models import inventory, pick


class FakeResp:
    def __init__(self, status, payload):
        self.status_code = status
        self._payload = payload

    def json(self):
        return self._payload


class FakeClient:
    def __init__(self, routes):
        self.routes = routes

    def get(self, url):
        if url not in self.routes:
            raise ConnectionError(url)
        return self.routes[url]

    def close(self):
        pass


def test_pick_prefers_a_loaded_vision_model():
    choices = [
        {"vendor": "ollama", "model": "llama3:8b", "spec": "ollama:llama3:8b", "loaded": True, "vision": False},
        {"vendor": "ollama", "model": "qwen3-vl:4b-instruct", "spec": "ollama:qwen3-vl:4b-instruct", "loaded": True, "vision": True},
        {"vendor": "lmstudio", "model": "llava", "spec": "lmstudio:llava", "loaded": False, "vision": True},
    ]
    got = pick(choices, ["whisper:turbo"], "", "")
    assert got["planner"] == "ollama:qwen3-vl:4b-instruct"
    assert got["speech"] == "whisper:turbo"


def test_pick_keeps_a_model_that_is_still_there():
    choices = [
        {"vendor": "ollama", "model": "qwen3-vl:4b-instruct", "spec": "ollama:qwen3-vl:4b-instruct", "loaded": False, "vision": True},
        {"vendor": "lmstudio", "model": "llava", "spec": "lmstudio:llava", "loaded": True, "vision": True},
    ]
    got = pick(choices, ["whisper:small", "whisper:turbo"], "ollama:qwen3-vl:4b-instruct", "whisper:small")
    assert got == {"planner": "ollama:qwen3-vl:4b-instruct", "speech": "whisper:small"}


def test_inventory_lists_running_ollama_and_skips_dead_servers(monkeypatch):
    monkeypatch.setattr("freefall.local_models.installed_speech", lambda: ["whisper:turbo"])
    client = FakeClient(
        {
            "http://localhost:11434/v1/models": FakeResp(200, {"data": [{"id": "qwen3-vl:4b-instruct"}]}),
            "http://localhost:11434/api/ps": FakeResp(200, {"models": [{"name": "qwen3-vl:4b-instruct"}]}),
        }
    )
    got = inventory(Config(provider="ollama:qwen3-vl:4b-instruct", stt="whisper:turbo"), client=client)
    assert got["ollama"] == ["qwen3-vl:4b-instruct"]
    assert got["loaded"] == ["qwen3-vl:4b-instruct"]
    assert got["speech_installed"] == ["whisper:turbo"]
    ollama = next(s for s in got["servers"] if s["vendor"] == "ollama")
    assert ollama["running"] is True
    assert next(s for s in got["servers"] if s["vendor"] == "lmstudio")["running"] is False
    assert got["connect"]["planner"] == "ollama:qwen3-vl:4b-instruct"
